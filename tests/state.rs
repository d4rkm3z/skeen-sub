#![cfg(unix)]

use serde_json::Value;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::thread;
use std::time::{Duration, Instant};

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
        self.update_command(first).output().unwrap()
    }

    fn update_command(&self, first: &Path) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_skeen-sub"));
        command
            .arg("update")
            .arg(&self.state)
            .arg(&self.checker)
            .args([TEMPLATE, "proxy", "mock-a"])
            .arg(first)
            .arg("mock-b")
            .arg(&self.feed);
        command
    }

    fn status(&self) -> Output {
        Command::new(env!("CARGO_BIN_EXE_skeen-sub"))
            .arg("status")
            .arg(&self.state)
            .output()
            .unwrap()
    }

    fn rollback(&self) -> Output {
        Command::new(env!("CARGO_BIN_EXE_skeen-sub"))
            .arg("rollback")
            .arg(&self.state)
            .arg(&self.checker)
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
fn healthy_source_can_publish_alongside_an_accepted_stale_feed() {
    let tmp = TestRun::new();
    let initial = report(tmp.update(PLAIN.as_ref()));
    let cached = fs::read(&tmp.feed).unwrap();
    fs::write(&tmp.feed, "invalid response").unwrap();
    let healthy = tmp.state.join("updated-a.txt");
    let upgraded = |revision: u16| {
        let feed = fs::read_to_string(PLAIN).unwrap().replace(
            "11111111-1111-4111-8111-111111111111",
            &format!("11111111-1111-4111-8111-{revision:012}"),
        );
        fs::write(&healthy, feed).unwrap();
        report(tmp.update(&healthy))
    };

    let second = upgraded(1);
    assert_eq!(second["result"], "published");
    assert_ne!(second["config"], initial["config"]);
    assert_eq!(second["sources"]["mock-a"]["status"], "fresh");
    assert_eq!(second["sources"]["mock-b"]["status"], "stale");
    let third = upgraded(2);
    let config = Path::new(third["config"].as_str().unwrap());
    let generation = config.parent().unwrap();
    assert_eq!(
        fs::read(tmp.state.join(generation).join("mock-b.feed")).unwrap(),
        cached
    );
    assert_eq!(generation_count(&tmp.state), 2);
    assert!(!tmp.state.join(initial["config"].as_str().unwrap()).exists());
    assert_eq!(report(tmp.rollback())["config"], second["config"]);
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

#[test]
fn rollback_restores_previous_accepted_config_and_sources_together() {
    let tmp = TestRun::new();
    let first = report(tmp.update(PLAIN.as_ref()));
    assert!(!tmp.rollback().status.success());

    let changed = fs::read(PLAIN).unwrap();
    fs::write(&tmp.feed, changed).unwrap();
    let second = report(tmp.update(PLAIN.as_ref()));
    assert_ne!(second["config"], first["config"]);

    let original_checker = fs::read(&tmp.checker).unwrap();
    fs::write(&tmp.checker, "#!/bin/sh\necho PRIVATE-DETAIL >&2\nexit 1\n").unwrap();
    let rejected = tmp.rollback();
    assert!(!rejected.status.success());
    assert!(!String::from_utf8_lossy(&rejected.stderr).contains("PRIVATE"));
    assert_eq!(report(tmp.status())["config"], second["config"]);
    fs::write(&tmp.checker, original_checker).unwrap();

    let restored = report(tmp.rollback());
    assert_eq!(restored["result"], "rolled_back");
    assert_eq!(restored["config"], first["config"]);
    let generation = Path::new(restored["config"].as_str().unwrap())
        .parent()
        .unwrap();
    assert_eq!(
        fs::read(tmp.state.join(generation).join("mock-b.feed")).unwrap(),
        fs::read(BASE64).unwrap()
    );
    assert_eq!(report(tmp.rollback())["config"], second["config"]);
}

#[test]
fn interrupted_writer_cannot_publish_and_next_update_recovers() {
    let tmp = TestRun::new();
    let initial = report(tmp.update(PLAIN.as_ref()));
    fs::write(&tmp.feed, fs::read(PLAIN).unwrap()).unwrap();

    let original_checker = fs::read(&tmp.checker).unwrap();
    let ready = tmp.state.join("test-checker-ready");
    let hold = tmp.state.join("test-checker-hold");
    fs::write(&hold, "").unwrap();
    fs::write(
        &tmp.checker,
        concat!(
            "#!/bin/sh\n",
            ": > \"$TEST_CHECKER_READY\"\n",
            "while [ -e \"$TEST_CHECKER_HOLD\" ]; do sleep 0.02; done\n",
            "exit 1\n",
        ),
    )
    .unwrap();
    let mut child = tmp
        .update_command(PLAIN.as_ref())
        .env("TEST_CHECKER_READY", &ready)
        .env("TEST_CHECKER_HOLD", &hold)
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !ready.exists() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    let busy = tmp.update(PLAIN.as_ref());
    child.kill().unwrap();
    child.wait().unwrap();
    fs::remove_file(hold).unwrap();
    assert!(
        ready.exists(),
        "writer must reach validation before being interrupted"
    );
    assert!(String::from_utf8_lossy(&busy.stderr).contains("State is busy"));
    assert_eq!(report(tmp.status())["config"], initial["config"]);
    assert_eq!(generation_count(&tmp.state), 2);

    fs::write(&tmp.checker, original_checker).unwrap();
    let recovered = report(tmp.update(PLAIN.as_ref()));
    assert_ne!(recovered["config"], initial["config"]);
    assert_eq!(generation_count(&tmp.state), 2);
}

#[test]
fn keeps_old_snapshots_without_expiry_when_all_sources_fail() {
    let tmp = TestRun::new();
    let initial = report(tmp.update(PLAIN.as_ref()));
    let path = tmp.state.join("index.json");
    let mut index: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    for source in ["mock-a", "mock-b"] {
        index["current"]["sources"][source]["accepted_at_unix"] = 1.into();
    }
    fs::write(path, serde_json::to_vec(&index).unwrap()).unwrap();
    fs::write(&tmp.feed, "invalid").unwrap();
    let result = report(tmp.update(tmp.state.join("no-feed").as_ref()));
    assert_eq!(result["config"], initial["config"]);
    assert_eq!(result["result"], "kept");
    for source in ["mock-a", "mock-b"] {
        assert_eq!(result["sources"][source]["status"], "stale");
        assert!(result["sources"][source]["age_seconds"].as_u64().unwrap() > 31_536_000);
    }
}

#[test]
fn cosmetic_feed_changes_do_not_replace_the_previous_config() {
    let tmp = TestRun::new();
    let initial = report(tmp.update(PLAIN.as_ref()));
    fs::write(&tmp.feed, fs::read(PLAIN).unwrap()).unwrap();
    let second = report(tmp.update(PLAIN.as_ref()));
    assert_ne!(second["config"], initial["config"]);

    let body = fs::read_to_string(&tmp.feed).unwrap();
    fs::write(&tmp.feed, format!("\n{body}\n")).unwrap();
    let unchanged = report(tmp.update(PLAIN.as_ref()));
    assert_eq!(unchanged["result"], "unchanged");
    assert_eq!(unchanged["config"], second["config"]);
    assert_eq!(report(tmp.rollback())["config"], initial["config"]);
}

#[test]
fn state_commands_reject_directories_accessible_to_group_or_others() {
    let tmp = TestRun::new();
    let initial = report(tmp.update(PLAIN.as_ref()));
    let index = tmp.state.join("index.json");
    let original_index = fs::read(&index).unwrap();
    let config = tmp.state.join(initial["config"].as_str().unwrap());
    let original_config = fs::read(&config).unwrap();

    for mode in [0o750, 0o705] {
        fs::set_permissions(&tmp.state, fs::Permissions::from_mode(mode)).unwrap();
        for (command, output) in [
            ("update", tmp.update(PLAIN.as_ref())),
            ("status", tmp.status()),
            ("rollback", tmp.rollback()),
        ] {
            assert!(!output.status.success(), "{command} accepted mode {mode:o}");
            assert!(output.stdout.is_empty());
            assert!(
                String::from_utf8_lossy(&output.stderr).contains("State directory must be private"),
                "{command} must reject directory permissions before using the state"
            );
        }
        assert_eq!(fs::read(&index).unwrap(), original_index);
        assert_eq!(fs::read(&config).unwrap(), original_config);
        assert_eq!(generation_count(&tmp.state), 1);
    }

    fs::set_permissions(&tmp.state, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(report(tmp.status())["config"], initial["config"]);
}

#[test]
fn update_keeps_the_accepted_generation_when_the_default_endpoint_becomes_shared() {
    let tmp = TestRun::new();
    let initial = report(tmp.update(PLAIN.as_ref()));
    let index = tmp.state.join("index.json");
    let original_index = fs::read(&index).unwrap();
    let config = tmp.state.join(initial["config"].as_str().unwrap());
    let original_config = fs::read(&config).unwrap();
    let published: Value = serde_json::from_slice(&original_config).unwrap();
    assert_eq!(
        published["outbounds"][0]["default"],
        "mock-a@ws.example.invalid:443"
    );

    let original_feed = fs::read_to_string(PLAIN).unwrap();
    let second_profile = original_feed.replace("path=%2Fproxy", "path=%2Fother");
    assert_ne!(original_feed, second_profile);
    let expanded_feed = tmp.feed.with_file_name("expanded-feed.txt");
    fs::write(
        &expanded_feed,
        format!(
            "{}\n{}\n",
            original_feed.trim_end(),
            second_profile.trim_end()
        ),
    )
    .unwrap();

    let failed = tmp.update(&expanded_feed);
    assert!(
        !failed.status.success(),
        "update accepted an ambiguous default"
    );
    assert!(failed.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&failed.stderr)
            .contains("Selector default must reference a member.")
    );
    assert_eq!(fs::read(&index).unwrap(), original_index);
    assert_eq!(fs::read(&config).unwrap(), original_config);
    assert_eq!(
        fs::read(config.with_file_name("mock-a.feed")).unwrap(),
        original_feed.as_bytes()
    );
    assert_eq!(report(tmp.status())["config"], initial["config"]);
    assert_eq!(generation_count(&tmp.state), 1);
}

#[test]
fn corrupt_index_leaves_generations_untouched() {
    let tmp = TestRun::new();
    let initial = report(tmp.update(PLAIN.as_ref()));
    let index = tmp.state.join("index.json");
    fs::write(&index, b"{").unwrap();
    assert!(!tmp.update(PLAIN.as_ref()).status.success());
    assert!(!tmp.status().status.success());
    assert_eq!(fs::read(index).unwrap(), b"{");
    assert!(
        tmp.state
            .join(initial["config"].as_str().unwrap())
            .is_file()
    );
}

fn generation_count(state: &Path) -> usize {
    fs::read_dir(state)
        .unwrap()
        .filter(|entry| {
            entry
                .as_ref()
                .unwrap()
                .file_name()
                .to_str()
                .unwrap()
                .starts_with("skeen-sub-gen-")
        })
        .count()
}
