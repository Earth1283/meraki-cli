use std::collections::HashMap;

use serde_json::{json, Map, Value};

use crate::error::{MerakiError, Result};

/// Escapes a string the way seroval does inside string values and object keys.
pub fn escape_seroval_string(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\u{0008}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\u{000C}' => out.push_str("\\f"),
            '<' => out.push_str("\\x3C"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            other => out.push(other),
        }
    }
    out
}

/// Unescapes a seroval-escaped string (handling `\xHH`, `\uHHHH`, `\n`, `\r`, `\b`, `\t`, `\f`, etc.).
pub fn unescape_seroval_string(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' && i + 1 < chars.len() {
            match chars[i + 1] {
                'n' => {
                    out.push('\n');
                    i += 2;
                }
                'r' => {
                    out.push('\r');
                    i += 2;
                }
                'b' => {
                    out.push('\u{0008}');
                    i += 2;
                }
                't' => {
                    out.push('\t');
                    i += 2;
                }
                'f' => {
                    out.push('\u{000C}');
                    i += 2;
                }
                'x' if i + 3 < chars.len() => {
                    let hex: String = chars[i + 2..i + 4].iter().collect();
                    if let Ok(code) = u32::from_str_radix(&hex, 16) {
                        if let Some(c) = char::from_u32(code) {
                            out.push(c);
                            i += 4;
                            continue;
                        }
                    }
                    out.push('x');
                    i += 2;
                }
                'u' if i + 5 < chars.len() => {
                    let hex: String = chars[i + 2..i + 6].iter().collect();
                    if let Ok(code) = u32::from_str_radix(&hex, 16) {
                        if (0xD800..=0xDBFF).contains(&code)
                            && i + 11 < chars.len()
                            && chars[i + 6] == '\\'
                            && chars[i + 7] == 'u'
                        {
                            let low_hex: String = chars[i + 8..i + 12].iter().collect();
                            if let Ok(low) = u32::from_str_radix(&low_hex, 16) {
                                if (0xDC00..=0xDFFF).contains(&low) {
                                    let combined =
                                        0x10000 + (((code - 0xD800) << 10) | (low - 0xDC00));
                                    if let Some(c) = char::from_u32(combined) {
                                        out.push(c);
                                        i += 12;
                                        continue;
                                    }
                                }
                            }
                        }
                        if let Some(c) = char::from_u32(code) {
                            out.push(c);
                            i += 6;
                            continue;
                        }
                    }
                    out.push('u');
                    i += 2;
                }
                other => {
                    out.push(other);
                    i += 2;
                }
            }
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

fn encode_node(value: &Value, next_id: &mut usize) -> Result<Value> {
    match value {
        Value::Null => Ok(json!({ "t": 2, "s": 0 })),
        Value::Bool(b) => Ok(json!({ "t": 2, "s": if *b { 2 } else { 3 } })),
        Value::Number(n) => Ok(json!({ "t": 0, "s": n })),
        Value::String(s) => Ok(json!({ "t": 1, "s": escape_seroval_string(s) })),
        Value::Array(items) => {
            let id = *next_id;
            *next_id += 1;
            let mut encoded = Vec::with_capacity(items.len());
            for item in items {
                encoded.push(encode_node(item, next_id)?);
            }
            Ok(json!({ "t": 9, "i": id, "a": encoded, "o": 0 }))
        }
        Value::Object(map) => {
            let id = *next_id;
            *next_id += 1;
            let mut keys = Vec::with_capacity(map.len());
            let mut vals = Vec::with_capacity(map.len());
            for (k, v) in map {
                keys.push(Value::String(escape_seroval_string(k)));
                vals.push(encode_node(v, next_id)?);
            }
            Ok(json!({ "t": 10, "i": id, "p": { "k": keys, "v": vals }, "o": 0 }))
        }
    }
}

/// Encodes `{ data }` into a TanStack Start / seroval server function request body.
pub fn encode_server_fn_body(data: &Value) -> Result<Value> {
    let mut next_id = 0usize;
    let wrapper = json!({ "data": data });
    let t = encode_node(&wrapper, &mut next_id)?;
    Ok(json!({ "t": t, "f": 127, "m": [] }))
}

fn decode_node(node: &Value, refs: &mut HashMap<u64, Value>) -> Result<Value> {
    if node.is_null() {
        return Ok(Value::Null);
    }
    let obj = node
        .as_object()
        .ok_or_else(|| MerakiError::Seroval("seroval node must be an object or null".to_string()))?;
    let t = obj
        .get("t")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| MerakiError::Seroval("seroval node missing integer `t`".to_string()))?;

    match t {
        0 => Ok(obj.get("s").cloned().unwrap_or(Value::Null)),
        1 => {
            let s = obj
                .get("s")
                .and_then(|v| v.as_str())
                .ok_or_else(|| MerakiError::Seroval("seroval string node missing `s`".to_string()))?;
            Ok(Value::String(unescape_seroval_string(s)))
        }
        2 => {
            let s = obj
                .get("s")
                .and_then(|v| v.as_u64())
                .ok_or_else(|| MerakiError::Seroval("seroval constant node missing `s`".to_string()))?;
            match s {
                0 | 1 | 5 | 6 | 7 => Ok(Value::Null), // null, undefined, Infinity, -Infinity, NaN
                2 => Ok(Value::Bool(true)),
                3 => Ok(Value::Bool(false)),
                4 => Ok(json!(0)),
                other => Err(MerakiError::Seroval(format!(
                    "unknown seroval constant {other}"
                ))),
            }
        }
        4 => {
            let id = obj
                .get("i")
                .and_then(|v| v.as_u64())
                .ok_or_else(|| MerakiError::Seroval("seroval ref node missing `i`".to_string()))?;
            refs.get(&id).cloned().ok_or_else(|| {
                MerakiError::Seroval(format!("seroval reference to unknown node {id}"))
            })
        }
        9 => {
            let id = obj
                .get("i")
                .and_then(|v| v.as_u64())
                .ok_or_else(|| MerakiError::Seroval("seroval array node missing `i`".to_string()))?;
            let arr = obj
                .get("a")
                .and_then(|v| v.as_array())
                .ok_or_else(|| MerakiError::Seroval("seroval array node missing `a`".to_string()))?;
            let mut out = Vec::with_capacity(arr.len());
            for item in arr {
                out.push(decode_node(item, refs)?);
            }
            let val = Value::Array(out);
            refs.insert(id, val.clone());
            Ok(val)
        }
        10 | 11 => {
            let id = obj
                .get("i")
                .and_then(|v| v.as_u64())
                .ok_or_else(|| MerakiError::Seroval("seroval object node missing `i`".to_string()))?;
            let p = obj
                .get("p")
                .and_then(|v| v.as_object())
                .ok_or_else(|| MerakiError::Seroval("seroval object node missing `p`".to_string()))?;
            let keys = p
                .get("k")
                .and_then(|v| v.as_array())
                .ok_or_else(|| MerakiError::Seroval("seroval object node missing `p.k`".to_string()))?;
            let vals = p
                .get("v")
                .and_then(|v| v.as_array())
                .ok_or_else(|| MerakiError::Seroval("seroval object node missing `p.v`".to_string()))?;
            if keys.len() != vals.len() {
                return Err(MerakiError::Seroval(
                    "seroval object keys/values length mismatch".to_string(),
                ));
            }
            let mut map = Map::new();
            for (k, v) in keys.iter().zip(vals.iter()) {
                let raw_key = k.as_str().ok_or_else(|| {
                    MerakiError::Seroval("seroval object key must be a string".to_string())
                })?;
                map.insert(unescape_seroval_string(raw_key), decode_node(v, refs)?);
            }
            let val = Value::Object(map);
            refs.insert(id, val.clone());
            Ok(val)
        }
        other => Err(MerakiError::Seroval(format!(
            "unsupported seroval node type {other}"
        ))),
    }
}

pub fn decode_seroval(node: &Value) -> Result<Value> {
    let mut refs = HashMap::new();
    decode_node(node, &mut refs)
}

/// Decodes a server function JSON response into `(result, error)`.
pub fn decode_server_fn_response(body: &Value) -> Result<(Option<Value>, Option<Value>)> {
    let decoded = decode_seroval(body)?;
    let obj = decoded
        .as_object()
        .ok_or_else(|| MerakiError::Seroval("unexpected server function response".to_string()))?;
    let result = obj.get("result").filter(|v| !v.is_null()).cloned();
    let error = obj.get("error").filter(|v| !v.is_null()).cloned();
    Ok((result, error))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_escape_unescape() {
        let original = "hello \"world\" \\ <tag>\n\tline2\u{2028}end";
        let escaped = escape_seroval_string(original);
        assert!(escaped.contains("\\x3C"));
        assert_eq!(unescape_seroval_string(&escaped), original);
    }

    #[test]
    fn encode_and_decode_server_fn() {
        let payload = json!({
            "assessmentId": "quiz-1",
            "answers": [
                { "questionId": "q1", "response": { "choice": 2 } },
                { "questionId": "q2", "response": { "choice": 0 } }
            ],
            "flag": true,
            "note": null
        });
        let encoded = encode_server_fn_body(&payload).unwrap();
        assert_eq!(encoded["f"], 127);
        let decoded = decode_seroval(&encoded["t"]).unwrap();
        assert_eq!(decoded["data"], payload);
    }

    #[test]
    fn decode_response_with_backref_and_constants() {
        let body = json!({
            "t": 10,
            "i": 0,
            "p": {
                "k": ["result", "error"],
                "v": [
                    {
                        "t": 9,
                        "i": 1,
                        "a": [
                            { "t": 10, "i": 2, "p": { "k": ["id", "ok"], "v": [{ "t": 1, "s": "a\\x3Cb" }, { "t": 2, "s": 2 }] } },
                            { "t": 4, "i": 2 }
                        ]
                    },
                    { "t": 2, "s": 1 }
                ]
            }
        });
        let (result, error) = decode_server_fn_response(&body).unwrap();
        assert!(error.is_none());
        let arr = result.unwrap();
        assert_eq!(arr[0]["id"], "a<b");
        assert_eq!(arr[0]["ok"], true);
        assert_eq!(arr[1]["id"], "a<b");
    }
}
