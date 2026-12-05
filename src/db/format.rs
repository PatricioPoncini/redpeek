//! Turning raw Redis data into displayable text.

use redis::Value;

/// Bytes to text, replacing invalid UTF-8.
pub fn lossy(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Pretty-prints `text` if it looks like a JSON object or array.
pub fn pretty_json(text: &str) -> Option<String> {
    let trimmed = text.trim_start();
    if !(trimmed.starts_with('{') || trimmed.starts_with('[')) {
        return None;
    }
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    serde_json::to_string_pretty(&value).ok()
}

/// Minifies `text` if it is valid JSON (keeps key order).
pub fn compact_json(text: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    serde_json::to_string(&value).ok()
}

/// Formats a reply the way `redis-cli` does.
pub fn format_reply(value: &Value) -> Vec<String> {
    let mut out = Vec::new();
    render(value, &mut out);
    out
}

fn render(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Nil => out.push("(nil)".into()),
        Value::Int(n) => out.push(format!("(integer) {n}")),
        Value::Double(d) => out.push(format!("(double) {d}")),
        Value::Boolean(b) => out.push(format!("(boolean) {b}")),
        Value::Okay => out.push("OK".into()),
        Value::SimpleString(s) => out.push(s.clone()),
        Value::BulkString(bytes) => {
            for line in format!("{:?}", lossy(bytes)).lines() {
                out.push(line.to_string());
            }
        }
        Value::Array(items) | Value::Set(items) => render_list(items.iter(), out),
        Value::Map(pairs) => {
            if pairs.is_empty() {
                out.push("(empty map)".into());
            }
            for (i, (k, v)) in pairs.iter().enumerate() {
                let mut key = Vec::new();
                render(k, &mut key);
                let mut val = Vec::new();
                render(v, &mut val);
                let prefix = format!("{}# {} => ", i + 1, key.join(" "));
                push_prefixed(&prefix, val, out);
            }
        }
        other => out.push(format!("{other:?}")),
    }
}

fn render_list<'a>(items: impl ExactSizeIterator<Item = &'a Value>, out: &mut Vec<String>) {
    if items.len() == 0 {
        out.push("(empty array)".into());
        return;
    }
    for (i, item) in items.enumerate() {
        let mut sub = Vec::new();
        render(item, &mut sub);
        push_prefixed(&format!("{}) ", i + 1), sub, out);
    }
}

/// First line gets `prefix`, the rest are indented to align with it.
fn push_prefixed(prefix: &str, lines: Vec<String>, out: &mut Vec<String>) {
    let pad = " ".repeat(prefix.chars().count());
    for (j, line) in lines.into_iter().enumerate() {
        if j == 0 {
            out.push(format!("{prefix}{line}"));
        } else {
            out.push(format!("{pad}{line}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bulk(s: &str) -> Value {
        Value::BulkString(s.as_bytes().to_vec())
    }

    #[test]
    fn scalars() {
        assert_eq!(format_reply(&Value::Nil), ["(nil)"]);
        assert_eq!(format_reply(&Value::Int(3)), ["(integer) 3"]);
        assert_eq!(format_reply(&Value::Okay), ["OK"]);
        assert_eq!(format_reply(&bulk("hi")), ["\"hi\""]);
    }

    #[test]
    fn nested_arrays_are_indented() {
        let v = Value::Array(vec![bulk("a"), Value::Array(vec![bulk("b"), bulk("c")])]);
        assert_eq!(format_reply(&v), ["1) \"a\"", "2) 1) \"b\"", "   2) \"c\""]);
        assert_eq!(format_reply(&Value::Array(vec![])), ["(empty array)"]);
    }

    #[test]
    fn json_helpers() {
        assert_eq!(pretty_json("{\"a\":1}").unwrap(), "{\n  \"a\": 1\n}");
        assert!(pretty_json("hello").is_none());
        assert!(pretty_json("{broken").is_none());
        assert_eq!(
            compact_json("{\n \"b\": 1,\n \"a\": 2\n}").unwrap(),
            "{\"b\":1,\"a\":2}"
        );
    }
}
