//! Hand-edit friendly JSON printer: small arrays/objects stay on one line
//! (e.g. `"from": [0, 0]` or one shape per line), integral floats print without `.0`.

use serde_json::Value;

const MAX_LINE: usize = 140;

pub fn to_pretty(v: &Value) -> String {
    let mut out = String::new();
    write_value(&mut out, v, 0, 0);
    out.push('\n');
    out
}

fn number(n: &serde_json::Number) -> String {
    if let Some(f) = n.as_f64().filter(|_| n.is_f64()) {
        // Round away float noise, keep up to 4 decimals.
        crate::units::trim_num(f, 4)
    } else {
        n.to_string()
    }
}

fn compact(v: &Value) -> String {
    match v {
        Value::Number(n) => number(n),
        Value::Array(a) => {
            let parts: Vec<String> = a.iter().map(compact).collect();
            format!("[{}]", parts.join(", "))
        }
        Value::Object(o) if o.is_empty() => "{}".into(),
        Value::Object(o) => {
            let parts: Vec<String> = o
                .iter()
                .map(|(k, v)| format!("{}: {}", Value::String(k.clone()), compact(v)))
                .collect();
            format!("{{ {} }}", parts.join(", "))
        }
        other => other.to_string(),
    }
}

/// `prefix_len` is the number of chars already on the current line (indent + key).
fn write_value(out: &mut String, v: &Value, indent: usize, prefix_len: usize) {
    let c = compact(v);
    // Collections of objects (floors, shapes, items…) always get one element per line.
    let nested_objects = match v {
        Value::Object(o) => o
            .values()
            .any(|x| matches!(x, Value::Array(a) if a.iter().any(Value::is_object))),
        Value::Array(a) => a.len() > 1 && a.iter().any(Value::is_object),
        _ => false,
    };
    if prefix_len + c.len() <= MAX_LINE && !nested_objects {
        out.push_str(&c);
        return;
    }
    let pad = "  ".repeat(indent + 1);
    match v {
        Value::Array(a) => {
            out.push_str("[\n");
            for (i, x) in a.iter().enumerate() {
                out.push_str(&pad);
                write_value(out, x, indent + 1, pad.len());
                if i + 1 < a.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            out.push_str(&"  ".repeat(indent));
            out.push(']');
        }
        Value::Object(o) => {
            out.push_str("{\n");
            for (i, (k, x)) in o.iter().enumerate() {
                let key = format!("{}: ", Value::String(k.clone()));
                out.push_str(&pad);
                out.push_str(&key);
                write_value(out, x, indent + 1, pad.len() + key.len());
                if i + 1 < o.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            out.push_str(&"  ".repeat(indent));
            out.push('}');
        }
        _ => out.push_str(&c),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keeps_small_things_inline() {
        let v = json!({
            "name": "x",
            "shapes": [
                { "type": "line", "from": [0.0, 0.0], "to": [480.0, 0.5] },
                { "type": "text", "at": [1.0, 2.0], "text": "Kitchen" }
            ]
        });
        let s = to_pretty(&v);
        assert!(
            s.contains(r#"{ "type": "line", "from": [0, 0], "to": [480, 0.5] }"#),
            "{s}"
        );
        assert!(s.contains("\n  \"shapes\": [\n"), "{s}");
        assert_eq!(
            serde_json::from_str::<Value>(&s).unwrap(),
            json!({
                "name": "x",
                "shapes": [
                    { "type": "line", "from": [0, 0], "to": [480, 0.5] },
                    { "type": "text", "at": [1, 2], "text": "Kitchen" }
                ]
            })
        );
    }
}
