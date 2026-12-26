//! Model Context Protocol over standard input and output: one JSON-RPC message per line.
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};

/// Newest first. A client that asks for another version gets the newest.
const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// What a tool returns: values, and maybe a picture for the AI to look at.
pub struct Answer {
    pub data: Value,
    pub png: Option<Vec<u8>>,
}

impl From<Value> for Answer {
    fn from(data: Value) -> Answer {
        Answer { data, png: None }
    }
}

pub struct Tool {
    pub name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    /// JSON schema of the arguments.
    pub input: Value,
    /// False for tools that change something.
    pub read_only: bool,
    /// The error text goes to the AI, so it can correct its call.
    pub run: fn(&Value) -> Result<Answer, String>,
}

pub struct Server {
    pub name: &'static str,
    pub title: &'static str,
    pub version: &'static str,
    pub instructions: &'static str,
    pub tools: Vec<Tool>,
}

impl Server {
    /// Answers until the client closes the input.
    pub fn serve(&self, mut input: impl BufRead, mut output: impl Write) -> std::io::Result<()> {
        let mut line = Vec::new();
        while input.read_until(b'\n', &mut line)? > 0 {
            if !line.trim_ascii().is_empty() {
                if let Some(answer) = self.answer(&line) {
                    writeln!(output, "{answer}")?;
                    output.flush()?;
                }
            }
            line.clear();
        }
        Ok(())
    }

    /// None for notifications, which get no answer.
    fn answer(&self, line: &[u8]) -> Option<Value> {
        let fail = |id: Value, code: i32, text: &str| {
            Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": text}}))
        };
        let Ok(m) = serde_json::from_slice::<Value>(line) else {
            return fail(Value::Null, -32700, "not valid JSON");
        };
        let Some(method) = m["method"].as_str() else {
            return fail(m["id"].clone(), -32600, "no method");
        };
        let id = m.get("id")?.clone();
        let p = &m["params"];
        let result = match method {
            "initialize" => {
                let asked = p["protocolVersion"].as_str().unwrap_or_default();
                json!({
                    "protocolVersion": VERSIONS.iter().find(|v| **v == asked).unwrap_or(&VERSIONS[0]),
                    "capabilities": {"tools": {}},
                    "serverInfo": {"name": self.name, "title": self.title, "version": self.version},
                    "instructions": self.instructions,
                })
            }
            "ping" => json!({}),
            "tools/list" => json!({"tools": self.tools.iter().map(|t| json!({
                "name": t.name,
                "title": t.title,
                "description": t.description,
                "inputSchema": t.input,
                "annotations": {"readOnlyHint": t.read_only, "openWorldHint": false},
            })).collect::<Vec<_>>()}),
            "tools/call" => {
                let name = p["name"].as_str().unwrap_or_default();
                let Some(tool) = self.tools.iter().find(|t| t.name == name) else {
                    return fail(id, -32602, &format!("unknown tool: {name}"));
                };
                call(tool, &p["arguments"])
            }
            _ => return fail(id, -32601, &format!("unknown method: {method}")),
        };
        Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
    }
}

fn call(tool: &Tool, args: &Value) -> Value {
    let got = check(&tool.input, args).and_then(|_| {
        catch_unwind(AssertUnwindSafe(|| (tool.run)(args)))
            .unwrap_or_else(|_| Err("internal error in this tool".into()))
    });
    match got {
        Ok(a) => {
            let mut content = vec![json!({"type": "text", "text": a.data.to_string()})];
            if let Some(png) = a.png {
                content
                    .push(json!({"type": "image", "data": base64(&png), "mimeType": "image/png"}));
            }
            json!({"content": content, "structuredContent": a.data})
        }
        Err(e) => json!({"content": [{"type": "text", "text": e}], "isError": true}),
    }
}

/// Wrong names and types would otherwise be ignored silently, and the AI would trust the answer.
fn check(schema: &Value, args: &Value) -> Result<(), String> {
    let empty = serde_json::Map::new();
    let args = match args {
        Value::Null => &empty,
        Value::Object(o) => o,
        _ => return Err("arguments must be an object".into()),
    };
    let known = schema["properties"].as_object().unwrap_or(&empty);
    for (k, v) in args {
        let Some(p) = known.get(k) else {
            let names: Vec<_> = known.keys().map(String::as_str).collect();
            return Err(format!(
                "unknown argument {k:?}; known: {}",
                names.join(", ")
            ));
        };
        let ok = match p["type"].as_str().unwrap_or_default() {
            "string" => v.is_string(),
            "boolean" => v.is_boolean(),
            "integer" => v.as_u64().is_some(),
            "number" => v.is_number(),
            "array" => v.as_array().is_some_and(|a| {
                a.iter()
                    .all(|x| p["items"]["type"] != "string" || x.is_string())
            }),
            "object" => v.is_object(),
            _ => true,
        };
        if !ok {
            return Err(format!(
                "argument {k:?} must be of type {}",
                p["type"].as_str().unwrap_or_default()
            ));
        }
        if let Some(e) = p["enum"].as_array().filter(|e| !e.contains(v)) {
            return Err(format!(
                "argument {k:?} must be one of {}",
                Value::from(e.clone())
            ));
        }
    }
    match schema["required"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .find(|r| !args.contains_key(*r))
    {
        Some(r) => Err(format!("argument {r:?} is missing")),
        None => Ok(()),
    }
}

fn base64(data: &[u8]) -> String {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (0..3).fold(0u32, |n, i| n << 8 | u32::from(*c.get(i).unwrap_or(&0)));
        for i in 0..4 {
            out.push(if i > c.len() {
                '='
            } else {
                SIGNS[(n >> (18 - 6 * i)) as usize & 63] as char
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64() {
        for (a, b) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
        ] {
            assert_eq!(super::base64(a.as_bytes()), b);
        }
        assert_eq!(super::base64(&[0xfb, 0xff, 0xfe]), "+//+");
    }
}
