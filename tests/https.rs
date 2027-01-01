#![cfg(unix)]

use serde_json::Value;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

const TEMPLATE: &str = "tests/fixtures/subscriptions/sing-box-template.json";
const FEED: &str = "tests/fixtures/subscriptions/vless-plain.txt";
const SECRET: &str = "https://example.invalid/sub/PUBLIC_TEST_TOKEN";

fn write_executable(path: &Path, script: &str) {
    fs::write(path, script).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
}

#[test]
fn update_loads_https_from_private_url_file_and_reuses_snapshot_on_failure() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let state = root.join("state");
    let secret = root.join("subscription.url");
    fs::write(&secret, format!("{SECRET}\n")).unwrap();
    fs::set_permissions(&secret, fs::Permissions::from_mode(0o600)).unwrap();
    let curl = root.join("curl");
    write_executable(
        &curl,
        concat!(
            "#!/bin/sh\n",
            "case \"$*\" in *PUBLIC_TEST_TOKEN*) exit 90;; esac\n",
            "[ \"$1\" = '--disable' ] || exit 91\n",
            "IFS= read -r line || exit 92\n",
            "[ \"$line\" = 'url = \"https://example.invalid/sub/PUBLIC_TEST_TOKEN\"' ] || exit 93\n",
            "cat \"$MOCK_FEED\"\n",
            "printf '\\n200'\n",
        ),
    );
    let checker = root.join("checker");
    write_executable(&checker, "#!/bin/sh\n[ -s \"$3\" ]\n");
    let update = || {
        Command::new(env!("CARGO_BIN_EXE_skeen-sub"))
            .arg("update")
            .arg(&state)
            .arg(&checker)
            .args([TEMPLATE, "proxy", "--https", "mock-a"])
            .arg(&secret)
            .env("MOCK_FEED", FEED)
            .env("PATH", format!("{}:/usr/bin:/bin", root.display()))
            .output()
            .unwrap()
    };
    let first = update();
    assert!(
        first.status.success(),
        "HTTPS update should publish a candidate"
    );
    let first: Value = serde_json::from_slice(&first.stdout).unwrap();
    assert_eq!(first["result"], "published");

    write_executable(
        &curl,
        "#!/bin/sh\ncat >/dev/null\necho PUBLIC_TEST_TOKEN >&2\nexit 28\n",
    );
    let failed = update();
    assert!(failed.status.success());
    assert!(!String::from_utf8_lossy(&failed.stderr).contains("PUBLIC_TEST_TOKEN"));
    assert!(!String::from_utf8_lossy(&failed.stdout).contains("PUBLIC_TEST_TOKEN"));
    let failed: Value = serde_json::from_slice(&failed.stdout).unwrap();
    assert_eq!(failed["result"], "kept");
    assert_eq!(failed["config"], first["config"]);
    assert_eq!(failed["sources"]["mock-a"]["status"], "stale");
    assert_eq!(failed["sources"]["mock-a"]["failure"], "https_timeout");

    write_executable(
        &curl,
        "#!/bin/sh\ncat >/dev/null\nexec /usr/bin/head -c 2097152 /dev/zero\n",
    );
    let oversized = update();
    assert!(oversized.status.success());
    let oversized: Value = serde_json::from_slice(&oversized.stdout).unwrap();
    assert_eq!(oversized["config"], first["config"]);
    assert_eq!(oversized["sources"]["mock-a"]["failure"], "https_size");
}
