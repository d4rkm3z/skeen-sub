#![cfg(unix)]

use serde_json::Value;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const TEMPLATE: &str = "tests/fixtures/subscriptions/sing-box-template.json";
const PLAIN: &str = "tests/fixtures/subscriptions/vless-plain.txt";
const BASE64: &str = "tests/fixtures/subscriptions/vless-base64.txt";

struct TestRun {
    _temp: tempfile::TempDir,
    state: PathBuf,
    checker: PathBuf,
    feed: PathBuf,
}

impl TestRun {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let state = temp.path().join("state");
        let checker = temp.path().join("checker");
        let feed = temp.path().join("source.txt");
        fs::copy(BASE64, &feed).unwrap();
        fs::set_permissions(&feed, fs::Permissions::from_mode(0o600)).unwrap();
        fs::write(
            &checker,
            "#!/bin/sh\n[ \"$1\" = 'check' ] && [ \"$2\" = '-c' ] && [ -s \"$3\" ]\n",
        )
        .unwrap();
        fs::set_permissions(&checker, fs::Permissions::from_mode(0o700)).unwrap();
        Self {
            _temp: temp,
            state,
            checker,
            feed,
        }
    }

    fn update(&self, first: &Path) -> Output {
        Command::new(env!("CARGO_BIN_EXE_skeen-sub"))
            .arg("update")
            .arg(&self.state)
            .arg(&self.checker)
            .args([TEMPLATE, "proxy", "mock-a"])
            .arg(first)
            .arg("mock-b")
            .arg(&self.feed)
            .output()
            .unwrap()
    }

    fn status(&self) -> Output {
        Command::new(env!("CARGO_BIN_EXE_skeen-sub"))
            .arg("status")
            .arg(&self.state)
            .output()
            .unwrap()
    }
}

fn report(output: Output) -> Value {
    assert!(output.status.success(), "state command should succeed");
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn failed_source_keeps_accepted_snapshot_and_reports_its_age() {
    let tmp = TestRun::new();
    let initial = report(tmp.update(PLAIN.as_ref()));
    assert_eq!(initial["result"], "published");
    assert_eq!(initial["sources"]["mock-b"]["status"], "fresh");
    let old_data = fs::read(&tmp.feed).unwrap();
    fs::write(&tmp.feed, b"https://PRIVATE-TOKEN.invalid/bad-feed").unwrap();
    let updated = report(tmp.update(PLAIN.as_ref()));
    assert_eq!(updated["result"], "unchanged");
    assert_eq!(updated["config"], initial["config"]);
    assert_eq!(updated["sources"]["mock-b"]["status"], "stale");
    assert!(updated["sources"]["mock-b"]["age_seconds"].is_u64());
    assert_eq!(
        updated["sources"]["mock-b"]["accepted_at_unix"],
        initial["sources"]["mock-b"]["accepted_at_unix"]
    );
    assert_eq!(report(tmp.status())["sources"]["mock-b"]["status"], "stale");
    let generation = Path::new(updated["config"].as_str().unwrap())
        .parent()
        .unwrap();
    assert_eq!(
        fs::read(tmp.state.join(generation).join("mock-b.feed")).unwrap(),
        old_data
    );
}

#[test]
fn missing_first_snapshot_or_failed_checker_cannot_publish() {
    let tmp = TestRun::new();
    fs::write(&tmp.feed, b"PRIVATE-TOKEN").unwrap();
    let failed = tmp.update(PLAIN.as_ref());
    assert!(!failed.status.success());
    assert!(!tmp.state.join("index.json").exists());
    fs::copy(BASE64, &tmp.feed).unwrap();
    let initial = report(tmp.update(PLAIN.as_ref()));

    fs::write(&tmp.feed, fs::read(PLAIN).unwrap()).unwrap();
    fs::write(
        &tmp.checker,
        "#!/bin/sh\nprintf PRIVATE-ARG\nprintf PRIVATE-DIAGNOSTIC >&2\nexit 1\n",
    )
    .unwrap();
    let failed = tmp.update(PLAIN.as_ref());
    assert!(!failed.status.success());
    assert!(failed.stdout.is_empty());
    assert!(!String::from_utf8_lossy(&failed.stderr).contains("PRIVATE"));
    let current = report(tmp.status());
    assert_eq!(current["config"], initial["config"]);
    assert_eq!(
        current["sources"]["mock-b"]["accepted_at_unix"],
        initial["sources"]["mock-b"]["accepted_at_unix"]
    );
}
