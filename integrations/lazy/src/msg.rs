//! JSON-RPC 2.0 message helpers.

use serde_json::{Map, Value, json};

/// JSON-RPC parse error.
pub const PARSE_ERROR: i64 = -32700;
/// JSON-RPC method not found.
pub const METHOD_NOT_FOUND: i64 = -32601;
/// Implementation-defined server error used for "the real server is unavailable".
pub const SERVER_ERROR: i64 = -32000;

/// What a message is.
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// Has a method and a non-null id.
    Request {
        /// The request id.
        id: Value,
        /// The method name.
        method: String,
    },
    /// Has a method and no id.
    Notification {
        /// The method name.
        method: String,
    },
    /// Has a result or an error.
    Response {
        /// The id, `Null` when absent.
        id: Value,
    },
    /// A batch, or something that is not a JSON-RPC message.
    Other,
}

/// Works out what a parsed message is.
#[must_use]
pub fn classify(message: &Value) -> Kind {
    let Some(object) = message.as_object() else {
        return Kind::Other;
    };
    let method = object
        .get("method")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let id = object.get("id").filter(|id| !id.is_null()).cloned();
    match (method, id) {
        (Some(method), Some(id)) => Kind::Request { id, method },
        (Some(method), None) => Kind::Notification { method },
        (None, id) if object.contains_key("result") || object.contains_key("error") => {
            Kind::Response {
                id: id.unwrap_or(Value::Null),
            }
        }
        (None, _) => Kind::Other,
    }
}

/// A map key for an id. `1` and `"1"` stay distinct.
#[must_use]
pub fn id_key(id: &Value) -> String {
    id.to_string()
}

/// The method of a request or notification, for logs.
#[must_use]
pub fn method_of(message: &Value) -> &str {
    message.get("method").and_then(Value::as_str).unwrap_or("?")
}

/// A successful response.
#[must_use]
pub fn result(id: &Value, result: Value) -> Value {
    envelope(id, "result", result)
}

fn envelope(id: &Value, key: &str, body: Value) -> Value {
    let mut message = Map::new();
    message.insert("jsonrpc".into(), "2.0".into());
    message.insert("id".into(), id.clone());
    message.insert(key.into(), body);
    Value::Object(message)
}

/// An error response carrying a ready-made error object.
#[must_use]
pub fn error_object(id: &Value, error: Value) -> Value {
    envelope(id, "error", error)
}

/// An error response.
#[must_use]
pub fn error(id: &Value, code: i64, message: &str, data: Option<Value>) -> Value {
    let mut error = Map::new();
    error.insert("code".into(), code.into());
    error.insert("message".into(), message.into());
    if let Some(data) = data {
        error.insert("data".into(), data);
    }
    error_object(id, Value::Object(error))
}

/// A request.
#[must_use]
pub fn request(id: &str, method: &str, params: Value) -> Value {
    let mut message = envelope(&Value::String(id.to_owned()), "method", method.into());
    if let Some(object) = message.as_object_mut() {
        object.insert("params".into(), params);
    }
    message
}

/// A notification without parameters.
#[must_use]
pub fn notification(method: &str) -> Value {
    json!({"jsonrpc": "2.0", "method": method})
}

#[cfg(test)]
mod tests {
    use super::{Kind, classify, id_key};
    use serde_json::json;

    #[test]
    fn classifies() {
        let request = classify(&json!({"jsonrpc":"2.0","id":1,"method":"ping"}));
        assert_eq!(
            request,
            Kind::Request {
                id: json!(1),
                method: "ping".into()
            }
        );
        let note = classify(&json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
        assert_eq!(
            note,
            Kind::Notification {
                method: "notifications/initialized".into()
            }
        );
        let response = classify(&json!({"jsonrpc":"2.0","id":"a","result":{}}));
        assert_eq!(response, Kind::Response { id: json!("a") });
        assert_eq!(classify(&json!([1, 2])), Kind::Other);
        assert_ne!(id_key(&json!(1)), id_key(&json!("1")));
    }
}
