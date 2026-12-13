//! Reads of the legacy semantic AST that do not rely on an earlier schema check.
//!
//! The legacy entry points check their input against the built-in semantic
//! schema before reading it, so these reads normally succeed. They still
//! return `Err` naming the field, rather than panicking, when a value is
//! missing or has another type: a new caller or a looser schema then makes the
//! check unable to run instead of aborting the process.
use serde_json::Value;

/// The string at JSON pointer `pointer` of `v`.
pub(crate) fn text<'v>(v: &'v Value, pointer: &str) -> Result<&'v str, String> {
    v.pointer(pointer)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("semantic AST: {pointer} is not a string"))
}

/// The array at JSON pointer `pointer` of `v`.
pub(crate) fn list<'v>(v: &'v Value, pointer: &str) -> Result<&'v [Value], String> {
    v.pointer(pointer)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .ok_or_else(|| format!("semantic AST: {pointer} is not an array"))
}

/// The array at JSON pointer `pointer` of `v`, for changing it.
pub(crate) fn list_mut<'v>(v: &'v mut Value, pointer: &str) -> Result<&'v mut Vec<Value>, String> {
    v.pointer_mut(pointer)
        .and_then(Value::as_array_mut)
        .ok_or_else(|| format!("semantic AST: {pointer} is not an array"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn mistyped_or_missing_fields_are_errors() {
        let mut v = json!({"id": "a", "children": [1], "origins": [{"source": "s"}]});
        assert_eq!(text(&v, "/id"), Ok("a"));
        assert_eq!(text(&v, "/origins/0/source"), Ok("s"));
        assert_eq!(list(&v, "/children").map(<[Value]>::len), Ok(1));
        assert_eq!(
            text(&v, "/children"),
            Err("semantic AST: /children is not a string".into())
        );
        assert_eq!(
            list(&v, "/missing"),
            Err("semantic AST: /missing is not an array".into())
        );
        assert!(list_mut(&mut v, "/id").is_err());
        list_mut(&mut v, "/children")
            .map(|c| c.push(json!(2)))
            .unwrap();
        assert_eq!(v["children"], json!([1, 2]));
        assert!(text(&json!("x"), "/id").is_err());
    }
}
