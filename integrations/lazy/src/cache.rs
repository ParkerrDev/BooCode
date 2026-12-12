//! The on-disk record of a server's startup answers.

use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value, json};

use crate::error::Error;
use crate::frame::MAX_MESSAGE;

/// The cache file format version.
const FORMAT: u64 = 1;
/// Most protocol versions remembered per server.
const MAX_VERSIONS: usize = 16;

/// The list methods answered from the cache, in the order they are asked.
pub const LIST_METHODS: [&str; 4] = [
    "tools/list",
    "prompts/list",
    "resources/list",
    "resources/templates/list",
];

/// The array a list method's result carries.
#[must_use]
pub fn items_key(method: &str) -> Option<&'static str> {
    match method {
        "tools/list" => Some("tools"),
        "prompts/list" => Some("prompts"),
        "resources/list" => Some("resources"),
        "resources/templates/list" => Some("resourceTemplates"),
        _ => None,
    }
}

/// The notification that tells the client a list changed, with the
/// capability that allows it.
#[must_use]
pub fn changed_notice(method: &str) -> Option<(&'static str, &'static str)> {
    match method {
        "tools/list" => Some(("tools", "notifications/tools/list_changed")),
        "prompts/list" => Some(("prompts", "notifications/prompts/list_changed")),
        "resources/list" => Some(("resources", "notifications/resources/list_changed")),
        _ => None,
    }
}

/// What a server said at startup.
#[derive(Debug, Clone, PartialEq)]
pub struct Cache {
    /// The `initialize` result.
    pub initialize: Value,
    /// Protocol versions the server answered with (its own, and every
    /// requested one it echoed back).
    pub versions: Vec<String>,
    /// Per list method, `{"result": ...}` or `{"error": ...}`.
    pub lists: Map<String, Value>,
}

fn valid_entry(entry: &Value) -> bool {
    entry.get("result").is_some_and(Value::is_object)
        || entry.get("error").is_some_and(Value::is_object)
}

impl Cache {
    /// A cache holding only an `initialize` result.
    #[must_use]
    pub fn new(initialize: Value) -> Self {
        Self {
            initialize,
            versions: Vec::new(),
            lists: Map::new(),
        }
    }

    fn from_doc(doc: &Value) -> Option<Self> {
        if doc.get("mcp_lazy_cache").and_then(Value::as_u64) != Some(FORMAT) {
            return None;
        }
        let initialize = doc.get("initialize").filter(|v| v.is_object())?.clone();
        let versions = doc.get("protocol_versions")?.as_array()?;
        let versions = versions
            .iter()
            .filter_map(Value::as_str)
            .take(MAX_VERSIONS)
            .map(str::to_owned)
            .collect();
        let lists = doc.get("lists")?.as_object()?;
        let lists = lists
            .iter()
            .filter(|(method, entry)| items_key(method).is_some() && valid_entry(entry))
            .map(|(method, entry)| (method.clone(), entry.clone()))
            .collect();
        Some(Self {
            initialize,
            versions,
            lists,
        })
    }

    /// Reads a cache file. A missing file is `Ok(None)`.
    ///
    /// # Errors
    ///
    /// Returns an error when the file cannot be read, is too large, or is not
    /// a cache of this format.
    pub fn load(path: &Path) -> Result<Option<Self>, Error> {
        let file = match File::open(path) {
            Ok(file) => file,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(Error::io("open cache", e)),
        };
        let cap = u64::try_from(MAX_MESSAGE).unwrap_or(u64::MAX);
        let mut bytes = Vec::new();
        file.take(cap.saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(|e| Error::io("read cache", e))?;
        if bytes.len() > MAX_MESSAGE {
            return Err(Error::Cache("file is larger than 64 MiB".into()));
        }
        let doc: Value =
            serde_json::from_slice(&bytes).map_err(|_| Error::Cache("file is not JSON".into()))?;
        Self::from_doc(&doc)
            .map(Some)
            .ok_or_else(|| Error::Cache("file has an unknown shape".into()))
    }

    /// Writes the cache atomically (temporary file, fsync, rename).
    ///
    /// # Errors
    ///
    /// Returns an error when the directory or file cannot be written.
    pub fn save(&self, path: &Path, name: &str) -> Result<(), Error> {
        let written = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let doc = json!({
            "mcp_lazy_cache": FORMAT,
            "name": name,
            "written_at": written,
            "protocol_versions": self.versions,
            "initialize": self.initialize,
            "lists": self.lists,
        });
        let mut bytes = serde_json::to_vec_pretty(&doc)?;
        bytes.push(b'\n');
        if bytes.len() > MAX_MESSAGE {
            return Err(Error::Cache("cache exceeds 64 MiB".into()));
        }
        let dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(dir).map_err(|e| Error::io("create cache dir", e))?;
        let mut tmp =
            tempfile::NamedTempFile::new_in(dir).map_err(|e| Error::io("create cache", e))?;
        tmp.write_all(&bytes)
            .and_then(|()| tmp.as_file().sync_all())
            .map_err(|e| Error::io("write cache", e))?;
        tmp.persist(path)
            .map_err(|e| Error::io("publish cache", e.error))?;
        Ok(())
    }

    /// The `initialize` result for a client that asked for `requested`:
    /// the requested version when the server is known to speak it, else the
    /// cached one.
    #[must_use]
    pub fn initialize_result(&self, requested: Option<&str>) -> Value {
        let mut result = self.initialize.clone();
        let known = requested.filter(|v| self.versions.iter().any(|k| k == v));
        if let (Some(version), Some(object)) = (known, result.as_object_mut()) {
            object.insert("protocolVersion".into(), version.into());
        }
        result
    }

    /// The protocol version in the cached `initialize` result.
    #[must_use]
    pub fn version(&self) -> Option<&str> {
        self.initialize
            .get("protocolVersion")
            .and_then(Value::as_str)
    }

    /// Remembers which version the server answered for a requested one.
    pub fn note_version(&mut self, requested: Option<&str>, earlier: &[String]) {
        let answered = self.version().map(str::to_owned);
        let echoed = requested
            .filter(|r| answered.as_deref() == Some(*r))
            .map(str::to_owned);
        let mut versions: Vec<String> = answered.into_iter().chain(echoed).collect();
        versions.extend(earlier.iter().cloned());
        let mut seen = Vec::new();
        versions.retain(|v| {
            let fresh = !seen.contains(v);
            seen.push(v.clone());
            fresh
        });
        versions.truncate(MAX_VERSIONS);
        self.versions = versions;
    }

    /// The cached answer to a list method: `Ok(result)` or `Err(error)`.
    #[must_use]
    pub fn list_answer(&self, method: &str) -> Option<Result<Value, Value>> {
        let entry = self.lists.get(method)?;
        if let Some(result) = entry.get("result") {
            return Some(Ok(result.clone()));
        }
        entry.get("error").map(|error| Err(error.clone()))
    }

    /// Whether the cached capabilities let the shim announce a change to
    /// this list.
    #[must_use]
    pub fn allows_list_changed(&self, capability: &str) -> bool {
        let pointer = format!("/capabilities/{capability}/listChanged");
        self.initialize.pointer(&pointer).and_then(Value::as_bool) == Some(true)
    }
}

#[cfg(test)]
mod tests {
    use super::Cache;
    use serde_json::json;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn negotiates_known_versions_only() {
        let mut cache = Cache::new(json!({"protocolVersion": "2025-06-18", "capabilities": {}}));
        cache.note_version(Some("2025-11-25"), &[]);
        assert_eq!(cache.versions, vec!["2025-06-18".to_owned()]);
        let asked_new = cache.initialize_result(Some("2025-11-25"));
        assert_eq!(asked_new.get("protocolVersion"), Some(&json!("2025-06-18")));
        cache.note_version(Some("2025-06-18"), &["2025-03-26".to_owned()]);
        let asked_old = cache.initialize_result(Some("2025-03-26"));
        assert_eq!(asked_old.get("protocolVersion"), Some(&json!("2025-03-26")));
    }

    #[test]
    fn round_trips_through_a_file() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("x.json");
        let mut cache = Cache::new(
            json!({"protocolVersion": "2025-06-18", "capabilities": {"tools": {"listChanged": true}}}),
        );
        cache
            .lists
            .insert("tools/list".into(), json!({"result": {"tools": []}}));
        cache.save(&path, "x")?;
        let back = Cache::load(&path)?;
        assert_eq!(
            std::fs::metadata(&path)?.permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(back.as_ref(), Some(&cache));
        assert!(cache.allows_list_changed("tools"));
        assert!(!cache.allows_list_changed("prompts"));
        Ok(())
    }
}
