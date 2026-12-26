//! Talks to the server like an AI client: as a separate program, one JSON message per line.
#![cfg(windows)]

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

struct Client(Child, ChildStdin, BufReader<ChildStdout>);

impl Client {
    /// With settings of its own, so the test does not read the user's.
    fn new(config: &std::path::Path) -> Client {
        let mut c = Command::new(env!("CARGO_BIN_EXE_playcraft-mcp"))
            .env("PLAYCRAFT_CONFIG", config)
            .env("PLAYCRAFT_EXE", r"C:\Windows\System32\where.exe")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (i, o) = (c.stdin.take().unwrap(), c.stdout.take().unwrap());
        Client(c, i, BufReader::new(o))
    }
    fn ask(&mut self, method: &str, params: Value) -> Value {
        let m = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
        writeln!(self.1, "{m}").unwrap();
        let mut s = String::new();
        self.2.read_line(&mut s).unwrap();
        serde_json::from_str::<Value>(&s).unwrap()["result"].take()
    }
    /// The values and, if there is one, the picture.
    fn call(&mut self, tool: &str, args: Value) -> Result<(Value, Option<String>), String> {
        let r = self.ask("tools/call", json!({"name": tool, "arguments": args}));
        if r["isError"] == true {
            return Err(r["content"][0]["text"].as_str().unwrap().into());
        }
        let png = r["content"][1]["data"].as_str().map(str::to_string);
        Ok((r["structuredContent"].clone(), png))
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.0.kill();
    }
}

fn near(v: &Value, want: f64, by: f64) {
    assert!(
        (v.as_f64().unwrap() - want).abs() <= by,
        "{v} is not {want}"
    );
}

#[test]
fn all_tools() {
    let dir = std::env::temp_dir().join(format!("playcraft-mcp-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let config = dir.join("config.json");
    std::fs::write(&config, r#"{"music_folders":["C:\\Songs"]}"#).unwrap();
    let data = std::path::absolute(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../crates/pc-media/tests/data"
    ))
    .unwrap();
    let f = |name: &str| data.join(name).to_str().unwrap().to_string();
    let mut c = Client::new(&config);

    let hello = c.ask("initialize", json!({"protocolVersion": "2025-06-18"}));
    assert_eq!(hello["protocolVersion"], "2025-06-18");
    let tools = c.ask("tools/list", json!({}))["tools"].take();
    let changing: Vec<_> = tools
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["annotations"]["readOnlyHint"] == false)
        .map(|t| t["name"].clone())
        .collect();
    assert_eq!(changing, ["play"]);

    let (r, _) = c.call("library", json!({})).unwrap();
    assert_eq!(r["music_folders"], json!(["C:\\Songs"]));

    let (r, _) = c
        .call(
            "list_media",
            json!({"folder": data, "kind": "music", "tags": true}),
        )
        .unwrap();
    assert_eq!(r["total"], 5, "{r}");
    let (r, _) = c
        .call("list_media", json!({"folder": data, "max_results": 2}))
        .unwrap();
    assert_eq!((&r["total"], &r["shown"]), (&json!(10), &json!(2)), "{r}");

    let (r, _) = c
        .call("media_info", json!({"path": f("bframes.mp4")}))
        .unwrap();
    near(&r["seconds"], 5.0, 0.1);
    near(&r["video"]["pictures_per_second"], 30.0, 0.01);
    assert_eq!(
        (&r["video"]["width"], &r["video"]["height"]),
        (&json!(320), &json!(180))
    );
    assert_eq!(r["sound"].as_array().unwrap().len(), 1, "{r}");
    let (r, _) = c
        .call("media_info", json!({"path": f("tone.flac")}))
        .unwrap();
    assert!(
        r["video"].is_null() && r["sound"][0]["rate"] == 16_000,
        "{r}"
    );

    // 3 seconds of 440 Hz at -18.06 dB
    let (r, _) = c
        .call("measure_sound", json!({"path": f("tone.wav"), "track": 1}))
        .unwrap();
    near(&r["integrated_lufs"], -21.7, 0.3);
    near(&r["sample_peak_dbfs"], -18.1, 0.2);
    let e = c.call("measure_sound", json!({"path": f("tone.wav"), "track": 2}));
    assert!(e.unwrap_err().contains("1 sound tracks"));

    let (r, _) = c
        .call("measure_video", json!({"path": f("bframes.mp4")}))
        .unwrap();
    near(&r["pictures_per_second"], 30.0, 0.01);
    assert_eq!(
        (&r["pictures"], &r["black_parts"]),
        (&json!(150), &json!([]))
    );

    // Different times give different pictures, a time behind the end the last one.
    let mut shot = |t: f64| {
        c.call(
            "video_picture",
            json!({"path": f("bframes.mp4"), "seconds": t, "max_size": 160}),
        )
        .unwrap()
    };
    let (a, b, z) = (shot(0.0), shot(2.5), shot(99.0));
    assert_eq!((&b.0["width"], &b.0["height"]), (&json!(160), &json!(90)));
    near(&b.0["seconds"], 2.5, 0.001);
    near(&z.0["seconds"], 5.0, 0.05);
    assert!(a.1.as_ref().unwrap().starts_with("iVBORw0KGgo") && a.1 != b.1);

    for (tool, args) in [
        ("video_picture", json!({"path": f("tone.wav")})),
        ("song_cover", json!({"path": f("tone.wav")})),
        ("media_info", json!({"path": config})),
        ("media_info", json!({"path": f("none.mp4")})),
        ("play", json!({"paths": ["--write-icon", "x"]})),
        ("play", json!({"paths": [config]})),
    ] {
        assert!(c.call(tool, args.clone()).is_err(), "{tool} {args}");
    }
    // the stand-in for the player only has to start
    assert!(c.call("play", json!({"paths": [f("tone.wav")]})).is_ok());
    drop(c);
    let _ = std::fs::remove_dir_all(dir);
}
