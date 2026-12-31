//! The vectors in `fixtures/` are for consumers: this crate makes no request,
//! reads no answer and collects no files.
//!
//! Whether the inputs of a request are accepted is decided here by the crate
//! itself. What the vectors say beyond that is compared with the small readings
//! of sections 5.4 and 5.5 below. They keep the vectors free of slips, and say
//! nothing about any consumer.

use agent_recipe::contract::{InputValue, JsonValue, Operation, Place, ToolInput};
use agent_recipe::{load_recipe_dir, validate_recipe_dir};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

fn vectors(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join(name);
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

fn cases(vectors: &Value) -> impl Iterator<Item = (&str, &Value)> {
    let cases = vectors["cases"].as_array().unwrap();
    assert!(!cases.is_empty());
    cases.iter().map(|c| (c["name"].as_str().unwrap(), c))
}

/// The operation, after the validator has accepted it as part of a recipe.
fn operation(name: &str, operation: &Value) -> Operation {
    let tool = json!({"name": "t", "protocol": "http", "contract": {
        "id": "example.t", "version": "1.0.0", "implementation": {"version": "1.0.0"},
        "credential": {"ref": "t", "delivery": "none"}, "timeout_s": 1,
        "operations": [operation],
        "statuses": [{"status": 200, "class": "pass", "retry": "never"}],
    }});
    let dir = tempfile::tempdir().unwrap();
    for (file, text) in [
        (
            "recipe.yaml",
            "name: r\nversion: 0.1.0\ndefault_agent: main\n".to_string(),
        ),
        ("agents/main.yaml", "name: main\n".to_string()),
        // JSON is YAML.
        ("tools/t/tool.yaml", tool.to_string()),
    ] {
        let path = dir.path().join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let found: Vec<String> = validate_recipe_dir(dir.path())
        .iter()
        .map(|d| d.message.clone())
        .collect();
    assert!(found.is_empty(), "{name}: {found:?}");
    let mut recipe = load_recipe_dir(dir.path()).unwrap();
    let mut contract = recipe.tools.remove("t").unwrap().contract.unwrap();
    contract.operations.remove(0)
}

/// A number with a whole binary64 value is an integer, however it is written.
/// `serde_json` has already rounded a number with a fraction or an exponent,
/// correctly because of its feature `float_roundtrip`.
fn input_value(value: &Value) -> Option<InputValue<'_>> {
    match value {
        Value::String(text) => Some(InputValue::Text(text)),
        Value::Bool(boolean) => Some(InputValue::Boolean(*boolean)),
        Value::Number(number) => number
            .as_i64()
            .or_else(|| {
                let float = number.as_f64()?;
                (float.fract() == 0.0 && float.abs() < 9_007_199_254_740_992.0)
                    .then_some(float as i64)
            })
            .map(InputValue::Integer),
        _ => None,
    }
}

struct Call<'a> {
    operation: &'a Operation,
    inputs: &'a Map<String, Value>,
}

impl<'a> Call<'a> {
    /// The value for `text` in `place`: its input, or `None` for fixed text.
    /// `Err` when the crate refuses the input.
    fn fill(&self, text: &str, place: Place) -> Result<Option<InputValue<'a>>, ()> {
        let Some(name) = text.strip_prefix('{').and_then(|t| t.strip_suffix('}')) else {
            return Ok(None);
        };
        let input: &ToolInput = &self.operation.input.properties[name];
        let value = self.inputs.get(name).and_then(input_value).ok_or(())?;
        if input.accepts_at(value, place) {
            Ok(Some(value))
        } else {
            Err(())
        }
    }

    fn text(&self, text: &str, place: Place) -> Result<String, ()> {
        Ok(match self.fill(text, place)? {
            None if place == Place::Path => text.to_string(),
            None => encode(text),
            Some(InputValue::Text(value)) => encode(value),
            Some(InputValue::Integer(value)) => value.to_string(),
            Some(InputValue::Boolean(value)) => value.to_string(),
        })
    }

    fn json(&self, value: &JsonValue) -> Result<Value, ()> {
        Ok(match value {
            JsonValue::Text(text) => match self.fill(text, Place::Json)? {
                None => json!(text),
                Some(InputValue::Text(value)) => json!(value),
                Some(InputValue::Integer(value)) => json!(value),
                Some(InputValue::Boolean(value)) => json!(value),
            },
            JsonValue::Array(values) => values
                .iter()
                .map(|value| self.json(value))
                .collect::<Result<_, _>>()?,
            JsonValue::Object(members) => Value::Object(
                members
                    .iter()
                    .map(|(name, value)| Ok((name.clone(), self.json(value)?)))
                    .collect::<Result<_, ()>>()?,
            ),
            fixed => serde_json::to_value(fixed).unwrap(),
        })
    }

    fn request(&self, base_url: &str) -> Result<Value, ()> {
        let declared: BTreeSet<&String> = self.operation.input.properties.keys().collect();
        if declared != self.inputs.keys().collect() {
            return Err(());
        }
        let http = self.operation.http.as_ref().unwrap();
        let after_host = base_url.splitn(4, '/').nth(3).unwrap_or_default();
        let prefix = after_host.trim_end_matches('/');
        let mut path = if prefix.is_empty() {
            String::new()
        } else {
            format!("/{prefix}")
        };
        for segment in http.path.split('/').skip(1) {
            path.push('/');
            path.push_str(&self.text(segment, Place::Path)?);
        }
        let query = http
            .query
            .iter()
            .flatten()
            .map(|(name, value)| {
                Ok(format!(
                    "{}={}",
                    encode(name),
                    self.text(value, Place::Query)?
                ))
            })
            .collect::<Result<BTreeSet<String>, ()>>()?;
        let mut request = json!({
            "method": http.method, "path": path, "query": query,
            "headers": {"accept": "application/json"},
        });
        if let Some(members) = &http.json {
            request["body"] = self.json(&JsonValue::Object(members.clone()))?;
            request["headers"]["content-type"] = json!("application/json");
        }
        Ok(request)
    }
}

fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                char::from(b).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[test]
fn the_crate_accepts_and_refuses_the_inputs_of_the_requests() {
    let vectors = vectors("http-requests.json");
    assert_eq!(vectors["schema"], "apss.http-request-vectors/v1");
    for (name, case) in cases(&vectors) {
        let operation = operation(name, &case["operation"]);
        let call = Call {
            operation: &operation,
            inputs: case["inputs"].as_object().unwrap(),
        };
        let request = call.request(case["base_url"].as_str().unwrap());
        match case.get("request") {
            Some(expected) => {
                let mut expected = expected.clone();
                let query: BTreeSet<String> =
                    serde_json::from_value(expected["query"].take()).unwrap();
                expected["query"] = json!(query);
                assert_eq!(request, Ok(expected), "{name}");
            }
            None => {
                assert_eq!(case["refused"], true, "{name}");
                assert_eq!(request, Err(()), "{name}");
            }
        }
    }
}

fn bytes(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn the_answers_follow_section_5_4() {
    let vectors = vectors("http-answers.json");
    assert_eq!(vectors["schema"], "apss.http-answer-vectors/v1");
    for (name, case) in cases(&vectors) {
        let body = match case.get("body_hex") {
            Some(hex) => bytes(hex.as_str().unwrap()),
            None => case["body"].as_str().unwrap_or_default().into(),
        };
        let is_readable = if case["status"] == 204 {
            body.is_empty()
        } else {
            serde_json::from_slice::<Value>(&body).is_ok()
        };
        let listed = vectors["statuses"].as_array().unwrap();
        let class = listed
            .iter()
            .find(|s| s["status"] == case["status"])
            .filter(|_| is_readable)
            .map_or(&json!("unknown"), |s| &s["class"])
            .clone();
        assert_eq!(case["class"], class, "{name}");
    }
}

/// Splits an EBML element into its ID, its content and what follows it.
fn element(bytes: &[u8]) -> Option<(&[u8], &[u8], &[u8])> {
    let width = |rest: &[u8]| Some(rest.first()?.leading_zeros() as usize + 1);
    let (id, rest) = bytes.split_at_checked(width(bytes)?)?;
    let (size, rest) = rest.split_at_checked(width(rest)?)?;
    let marker = 0x80_u8.checked_shr(size.len() as u32 - 1)?;
    let size = size[1..]
        .iter()
        .fold(u64::from(size[0] ^ marker), |n, b| n << 8 | u64::from(*b));
    let (content, rest) = rest.split_at_checked(usize::try_from(size).ok()?)?;
    Some((id, content, rest))
}

/// The DocType in the first element, and nowhere else.
fn doc_type(bytes: &[u8]) -> Option<&[u8]> {
    let (_, mut children, _) = element(bytes)?;
    loop {
        let (id, content, rest) = element(children)?;
        if id == b"\x42\x82" {
            return Some(content);
        }
        children = rest;
    }
}

fn media_type(name: &str, content: &[u8]) -> Option<&'static str> {
    let found = if content.starts_with(b"\x89PNG\r\n\x1a\n") {
        ("image/png", &["png"][..])
    } else if content.starts_with(b"\xff\xd8\xff") {
        ("image/jpeg", &["jpg", "jpeg"][..])
    } else if content.starts_with(b"\x1a\x45\xdf\xa3") && doc_type(content) == Some(b"webm") {
        ("video/webm", &["webm"][..])
    } else if content.get(4..8) == Some(b"ftyp") {
        ("video/mp4", &["mp4"][..])
    } else {
        return None;
    };
    let (_, ending) = name.rsplit_once('.')?;
    found.1.contains(&ending).then_some(found.0)
}

fn collect(case: &Value, limits: &Value) -> Option<Vec<Value>> {
    if case["ended"] != "exited" || case["all_writers_ended"] != true {
        return None;
    }
    let is_name: ToolInput =
        serde_json::from_value(json!({"type": "string", "pattern": "[a-z0-9][a-z0-9._-]{0,63}"}))
            .unwrap();
    let mut files = Vec::new();
    let mut total = 0;
    for entry in case["entries"].as_array().unwrap() {
        let name = entry["name"].as_str().unwrap();
        let links = entry.get("hard_links").map_or(1, |n| n.as_u64().unwrap());
        if entry["kind"] != "file" || links != 1 || !is_name.accepts(name) {
            return None;
        }
        let content = bytes(entry["hex"].as_str().unwrap());
        let size = content.len() as u64;
        total += size;
        if size > limits["file_bytes"].as_u64().unwrap() {
            return None;
        }
        files.push(json!({"name": name, "type": media_type(name, &content)?, "size": size}));
    }
    let fits = files.len() as u64 <= limits["files"].as_u64().unwrap()
        && total <= limits["call_bytes"].as_u64().unwrap();
    fits.then_some(files)
}

/// All but the digests, which this crate has no function for.
#[test]
fn the_returned_files_follow_section_5_5() {
    let vectors = vectors("returned-files.json");
    assert_eq!(vectors["schema"], "apss.returned-files-vectors/v1");
    for (name, case) in cases(&vectors) {
        let expected = case.get("files").map(|files| {
            let mut files = files.as_array().unwrap().clone();
            for file in &mut files {
                let digest = file.as_object_mut().unwrap().remove("sha256").unwrap();
                assert_eq!(digest.as_str().unwrap().len(), 64, "{name}");
            }
            files
        });
        assert_eq!(expected.is_none(), case["refused"] == true, "{name}");
        assert_eq!(collect(case, &vectors["limits"]), expected, "{name}");
    }
}
