//! Parsed JSON that held values, wiped when it goes. The parser's own
//! scratch space is out of reach. Everything it hands over is not.

use serde_json::Value;
use zeroize::{Zeroize as _, Zeroizing};

/// A JSON value whose every string is wiped when it is dropped.
pub struct Parsed(pub Value);

impl Drop for Parsed {
    fn drop(&mut self) {
        wipe(&mut self.0);
    }
}

impl Parsed {
    /// # Errors
    ///
    /// When `bytes` is not JSON.
    pub fn read(bytes: &[u8]) -> serde_json::Result<Self> {
        serde_json::from_slice(bytes).map(Self)
    }
}

/// Wipe every string in `value`.
pub fn wipe(value: &mut Value) {
    let mut left = vec![value];
    // Each pass takes one value off, and a value is put on once.
    while let Some(next) = left.pop() {
        match next {
            Value::String(text) => text.zeroize(),
            Value::Array(list) => left.extend(list.iter_mut()),
            Value::Object(map) => left.extend(map.values_mut()),
            Value::Null | Value::Bool(_) | Value::Number(_) => {}
        }
    }
}

/// Counts what is written, and keeps none of it.
struct Count(usize);

impl std::io::Write for Count {
    fn write(&mut self, part: &[u8]) -> std::io::Result<usize> {
        self.0 = self.0.saturating_add(part.len());
        Ok(part.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// `value` as JSON text, in a buffer that never has to grow: growing would
/// leave copies behind that nobody wipes.
///
/// # Errors
///
/// When it cannot be written as JSON.
pub fn to_text(value: &Value) -> serde_json::Result<Zeroizing<Vec<u8>>> {
    let mut count = Count(0);
    serde_json::to_writer(&mut count, value)?;
    let mut text = Zeroizing::new(Vec::with_capacity(count.0));
    serde_json::to_writer(&mut *text, value)?;
    Ok(text)
}

/// Take a string out of a JSON object, so no copy of it stays there.
#[must_use]
pub fn take(from: &mut Value, key: &str) -> Option<Zeroizing<String>> {
    match from.as_object_mut()?.remove(key)? {
        Value::String(text) => Some(Zeroizing::new(text)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_string_is_wiped_however_deep() {
        let mut value = json!({ "a": ["one", { "b": "two" }], "c": 3, "d": "three" });
        wipe(&mut value);
        assert_eq!(value, json!({ "a": ["", { "b": "" }], "c": 3, "d": "" }));
    }

    #[test]
    fn text_is_written_without_growing() {
        let value = json!({ "a": "x".repeat(5000), "b": "\n\"" });
        let text = to_text(&value).unwrap();
        assert_eq!(serde_json::from_slice::<Value>(&text).unwrap(), value);
        assert!(text.capacity() < text.len() + 64);
    }
}
