//! Exercise the executable and compare published evidence byte for byte.
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};

fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_burn-replay"))
        .args(args)
        .output()
        .unwrap()
}

struct Sandbox(PathBuf);
impl Sandbox {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("burn replay {} {name}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
    fn file(&self, name: &str, data: &str) -> String {
        let path = self.0.join(name);
        fs::write(&path, data).unwrap();
        path.into_os_string().into_string().unwrap()
    }
    fn csv(&self, rows: &str) -> String {
        self.file(
            "bucket file.csv",
            &format!("version,service,utc_minute,total,failed\n{rows}"),
        )
    }
}
impl Drop for Sandbox {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
fn json(args: &[&str]) -> serde_json::Value {
    let r = cli(args);
    assert!(r.status.success(), "{:?}", r.stderr);
    serde_json::from_slice(&r.stdout).unwrap()
}

#[test]
fn published_replays() {
    for (args, path) in [
        (&["demo"][..], "evidence/demo.json"),
        (&["demo", "--html"], "evidence/timeline.html"),
        (&["replay", "fixtures/gap.csv"], "evidence/gap.json"),
        (&["replay", "fixtures/zero.csv"], "evidence/zero.json"),
    ] {
        let result = cli(args);
        assert!(result.status.success());
        assert_eq!(
            String::from_utf8(result.stdout).unwrap(),
            fs::read_to_string(path).unwrap()
        );
    }
}

#[test]
fn missing_is_not_zero() {
    let gap = json(&["replay", "fixtures/gap.csv"]);
    let zero = json(&["replay", "fixtures/zero.csv", "fixtures/policy.json"]);
    for key in ["dual", "single"] {
        assert_eq!(gap["services"][0]["last"][key], "unknown");
        assert!(gap["services"][0][key]["pages"][0]["resolved"].is_null());
        assert_eq!(zero["services"][0]["last"][key], "quiet");
        assert!(zero["services"][0][key]["pages"][0]["resolved"].is_string());
    }
}

#[test]
fn reject_invalid_data() {
    let temp = Sandbox::new("invalid");
    let valid = "1,a,2026-03-29T01:00Z,10,1";
    for row in [
        "1,a,2026-03-29T01:01+00:00,10,1",
        "1,a,2026-02-29T01:01Z,10,1",
        "1,a,2026-03-29T01:01Z,1,2",
        "1,a,2026-03-29T01:01Z,18446744073709551616,0",
        "1,a,2026-03-29T01:01Z,-1,0",
        "1,a,2026-03-29T00:59Z,10,1",
        "2,a,2026-03-29T01:01Z,10,1",
        valid,
    ] {
        let r = cli(&["replay", &temp.csv(&format!("{valid}\n{row}"))]);
        assert_eq!(r.status.code(), Some(2));
        assert!(r.stdout.is_empty());
    }
    let bad = temp.file(
        "policy.json",
        &include_str!("../fixtures/policy.json").replace("999000", "1000000"),
    );
    assert_eq!(
        cli(&["replay", &temp.csv(valid), &bad]).status.code(),
        Some(2)
    );
}

#[test]
fn escaped_names() {
    let temp = Sandbox::new("escape");
    let path = temp.csv("1,<script>&\"',2026-01-01T00:00Z,10,1");
    let result = cli(&["replay", &path, "--html"]);
    let html = String::from_utf8(result.stdout).unwrap();
    assert!(html.contains("&lt;script&gt;&amp;&quot;&#39;"));
    assert!(!html.contains("<script>"));
    assert_eq!(
        json(&["replay", &path])["services"][0]["name"],
        "<script>&\"'"
    );
}

#[test]
fn interleaving_flapping_and_dst() {
    let temp = Sandbox::new("interleave");
    let config = r#"{"slo_ppm":990000,"fast":{"long_minutes":1,"short_minutes":1,"burn_milli":1000},"slow":{"long_minutes":1,"short_minutes":1,"burn_milli":1000}}"#;
    let cfg = temp.file("test policy.json", config);
    for day in ["2026-03-29", "2026-10-25"] {
        let mut rows = String::new();
        for (time, errors) in [
            ("00:58", 2),
            ("00:59", 2),
            ("01:00", 1),
            ("01:01", 2),
            ("01:02", 0),
        ] {
            rows.push_str(&format!(
                "1,b,{day}T{time}Z,100,0\n1,a,{day}T{time}Z,100,{errors}\n"
            ));
        }
        let output = json(&["replay", &temp.csv(&rows), &cfg]);
        let services = &output["services"];
        assert_eq!(services[0]["name"], "a");
        let pages = services[0]["dual"]["pages"].as_array().unwrap();
        assert_eq!(pages.len(), 2);
        assert_eq!(pages[0]["resolved"], format!("{day}T01:00Z"));
        assert_eq!(pages[1]["opened"], format!("{day}T01:01Z"));
        assert_eq!(services[1]["dual"]["pages"], serde_json::json!([]));
    }
}
