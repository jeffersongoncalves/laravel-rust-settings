//! PHP `serialize()` / `unserialize()` for JSON values: Laravel's `encrypt($value)` encrypts the
//! PHP-serialized value, so encrypted settings must use the same format to be shared with PHP.

use serde_json::{Map, Value};

pub fn serialize(value: &Value) -> String {
    match value {
        Value::Null => "N;".into(),
        Value::Bool(b) => format!("b:{};", u8::from(*b)),
        Value::Number(n) if n.is_f64() => format!("d:{n};"),
        Value::Number(n) => format!("i:{n};"),
        Value::String(s) => format!("s:{}:\"{s}\";", s.len()),
        Value::Array(items) => array(
            items.len(),
            items
                .iter()
                .enumerate()
                .map(|(i, item)| (format!("i:{i};"), item)),
        ),
        Value::Object(map) => array(
            map.len(),
            map.iter().map(|(key, item)| {
                // PHP turns integer-like string keys into integer keys.
                let key = match key.parse::<i64>() {
                    Ok(int) if int.to_string() == *key => format!("i:{int};"),
                    _ => serialize(&Value::String(key.clone())),
                };
                (key, item)
            }),
        ),
    }
}

fn array<'a>(len: usize, entries: impl Iterator<Item = (String, &'a Value)>) -> String {
    let body: String = entries.map(|(key, item)| key + &serialize(item)).collect();
    format!("a:{len}:{{{body}}}")
}

/// `None` for anything that isn't a serialized scalar or array (objects are refused).
pub fn unserialize(text: &str) -> Option<Value> {
    let mut parser = Parser {
        bytes: text.as_bytes(),
        at: 0,
    };
    let value = parser.value()?;
    (parser.at == parser.bytes.len()).then_some(value)
}

struct Parser<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Parser<'_> {
    fn value(&mut self) -> Option<Value> {
        let tag = *self.bytes.get(self.at)?;
        if tag == b'N' {
            self.expect(b"N;")?;
            return Some(Value::Null);
        }
        self.expect(&[tag, b':'])?;
        Some(match tag {
            b'b' => Value::Bool(self.until(b';')? == "1"),
            b'i' => Value::from(self.until(b';')?.parse::<i64>().ok()?),
            b'd' => Value::from(self.until(b';')?.parse::<f64>().ok()?),
            b's' => Value::String(self.string()?),
            b'a' => {
                let len: usize = self.until(b':')?.parse().ok()?;
                self.expect(b"{")?;
                let mut entries = Vec::with_capacity(len);
                for _ in 0..len {
                    let key = match self.value()? {
                        Value::String(key) => key,
                        Value::Number(key) => key.to_string(),
                        _ => return None,
                    };
                    entries.push((key, self.value()?));
                }
                self.expect(b"}")?;
                if entries
                    .iter()
                    .enumerate()
                    .all(|(i, (key, _))| *key == i.to_string())
                {
                    Value::Array(entries.into_iter().map(|(_, item)| item).collect())
                } else {
                    Value::Object(entries.into_iter().collect::<Map<_, _>>())
                }
            }
            _ => return None,
        })
    }

    fn string(&mut self) -> Option<String> {
        let len: usize = self.until(b':')?.parse().ok()?;
        self.expect(b"\"")?;
        let text = std::str::from_utf8(self.bytes.get(self.at..self.at + len)?).ok()?;
        self.at += len;
        self.expect(b"\";")?;
        Some(text.to_owned())
    }

    fn until(&mut self, end: u8) -> Option<&str> {
        let start = self.at;
        let len = self.bytes[start..].iter().position(|&c| c == end)?;
        self.at = start + len + 1;
        std::str::from_utf8(&self.bytes[start..start + len]).ok()
    }

    fn expect(&mut self, prefix: &[u8]) -> Option<()> {
        self.bytes[self.at..].starts_with(prefix).then(|| {
            self.at += prefix.len();
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn round_trips_like_php() {
        let value = json!({"ERROR": "https://x/é", "list": [1, 2.5, true, null], "5": "five"});
        let text = serialize(&value);
        assert!(text.contains(r#"s:12:"https://x/é";"#), "byte length");
        assert!(text.contains(r#"i:5;s:4:"five";"#), "integer-like keys");
        assert_eq!(unserialize(&text), Some(value));
        assert_eq!(unserialize(r#"s:5:"hello";"#), Some(json!("hello")));
        assert_eq!(unserialize("a:0:{}"), Some(json!([])));
        assert_eq!(unserialize("s:5:\"hi\";"), None);
    }
}
