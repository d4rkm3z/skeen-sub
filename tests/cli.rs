use std::process::Command;

#[test]
fn release_cli_reports_package_version_and_commands() {
    let binary = env!("CARGO_BIN_EXE_skeen-sub");
    let version = Command::new(binary).arg("--version").output().unwrap();
    assert!(version.status.success());
    assert_eq!(
        String::from_utf8(version.stdout).unwrap(),
        concat!("skeen-sub ", env!("CARGO_PKG_VERSION"), "\n")
    );
    let help = Command::new(binary).arg("--help").output().unwrap();
    assert!(help.status.success());
    let help = String::from_utf8(help.stdout).unwrap();
    for command in ["generate", "update", "status", "rollback"] {
        assert!(help.contains(command));
    }
    assert!(!help.contains("development build"));
}

const TEMPLATE: &str = "tests/fixtures/subscriptions/sing-box-template.json";
const PLAIN: &str = "tests/fixtures/subscriptions/vless-plain.txt";
const BASE64: &str = "tests/fixtures/subscriptions/vless-base64.txt";
const VPS: &str = "tests/fixtures/subscriptions/vps-mock.txt";
const GROUPS: &str = "tests/fixtures/subscriptions/sing-box-groups-template.json";

#[test]
fn generate_binds_sources_to_selector_and_urltest() {
    let temp = tempfile::tempdir().unwrap();
    let candidate = temp.path().join("candidate.json");
    let result = Command::new(env!("CARGO_BIN_EXE_skeen-sub"))
        .args(["generate", GROUPS, "proxy"])
        .arg(&candidate)
        // The same feed under two source IDs must produce two distinct tags.
        .args([
            "a", PLAIN, "b", PLAIN, "--bind", "proxy", "a", "--bind", "auto", "b",
        ])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "configured source bindings must be accepted"
    );
    let config: serde_json::Value =
        serde_json::from_slice(&std::fs::read(candidate).unwrap()).unwrap();
    let template: serde_json::Value =
        serde_json::from_slice(&std::fs::read(GROUPS).unwrap()).unwrap();
    assert_eq!(config["dns"], template["dns"]);
    assert_eq!(config["route"], template["route"]);
    assert_eq!(
        config["outbounds"][0]["outbounds"],
        serde_json::json!(["auto", "local", "a@ws.example.invalid:443"])
    );
    assert_eq!(
        config["outbounds"][1]["outbounds"],
        serde_json::json!(["b@ws.example.invalid:443"])
    );
    assert_eq!(config["outbounds"][0]["default"], "auto");
    assert_eq!(config["outbounds"][1]["interval"], "3m");
    assert_eq!(config["outbounds"][2], template["outbounds"][2]);
}

#[test]
fn generate_rejects_invalid_bindings_and_tag_collisions() {
    let temp = tempfile::tempdir().unwrap();
    let candidate = temp.path().join("candidate.json");
    let collision = temp.path().join("collision.json");
    let mut template: serde_json::Value =
        serde_json::from_slice(&std::fs::read(GROUPS).unwrap()).unwrap();
    template["outbounds"][2]["tag"] = serde_json::json!("a@ws.example.invalid:443");
    template["outbounds"][0]["outbounds"][1] = serde_json::json!("a@ws.example.invalid:443");
    std::fs::write(&collision, serde_json::to_vec(&template).unwrap()).unwrap();
    for (template, binding, diagnostic) in [
        (GROUPS, vec!["--bind", "proxy", "unknown"], "Unknown source"),
        (
            GROUPS,
            vec!["--bind", "proxy", "a", "--bind", "proxy", "a"],
            "Duplicate group binding",
        ),
        (
            GROUPS,
            vec!["--bind", "proxy", "a", "--bind", "missing", "a"],
            "Group not found",
        ),
        (
            GROUPS,
            vec!["--bind", "proxy", "a", "--bind", "local", "a"],
            "must be a selector",
        ),
        (
            collision.to_str().unwrap(),
            vec!["--bind", "proxy", "a"],
            "Conflicting outbound",
        ),
    ] {
        let result = Command::new(env!("CARGO_BIN_EXE_skeen-sub"))
            .args(["generate", template, "proxy"])
            .arg(&candidate)
            .args(["a", PLAIN])
            .args(binding)
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert!(String::from_utf8_lossy(&result.stderr).contains(diagnostic));
        assert!(result.stdout.is_empty());
        assert!(!candidate.exists());
    }
}

#[test]
fn generate_accepts_local_mock_subscriptions() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("candidate.json");
    let output = Command::new(env!("CARGO_BIN_EXE_skeen-sub"))
        .args([
            "generate",
            TEMPLATE,
            "proxy",
            path.to_str().unwrap(),
            "mock-a",
            PLAIN,
            "mock-b",
            BASE64,
            "vps",
            VPS,
        ])
        .output()
        .unwrap();
    assert!(output.status.success(), "offline generation must succeed");
    let config: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(
        config["outbounds"][0]["outbounds"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    assert_eq!(config["outbounds"][1]["tag"], "local");
    let template: serde_json::Value =
        serde_json::from_slice(&std::fs::read(TEMPLATE).unwrap()).unwrap();
    assert_eq!(config["route"], template["route"]);
    assert_eq!(
        config["outbounds"][0]["default"],
        template["outbounds"][0]["default"]
    );
    assert_eq!(config["outbounds"][1], template["outbounds"][1]);
    let nodes = config["outbounds"].as_array().unwrap();
    assert!(
        nodes
            .iter()
            .any(|node| node["transport"]["service_name"] == "mock-service")
    );
    assert!(
        nodes
            .iter()
            .any(|node| node["type"] == "hysteria2" && node["password"] == "mock-password")
    );
}

#[cfg(unix)]
#[test]
fn generate_creates_private_deterministic_candidate_without_overwriting() {
    use std::os::unix::fs::PermissionsExt;

    let temp = tempfile::tempdir().unwrap();
    let first = temp.path().join("first.json");
    let second = temp.path().join("second.json");
    let reversed = temp.path().join("reversed.txt");
    let lines = std::fs::read_to_string(VPS).unwrap();
    std::fs::write(
        &reversed,
        lines.lines().rev().collect::<Vec<_>>().join("\n"),
    )
    .unwrap();
    let run = |destination: &std::path::Path, vps: &std::path::Path| {
        Command::new(env!("CARGO_BIN_EXE_skeen-sub"))
            .args(["generate", TEMPLATE, "proxy"])
            .arg(destination)
            .args(["mock-a", PLAIN, "vps"])
            .arg(vps)
            .output()
            .unwrap()
    };
    assert!(run(&first, VPS.as_ref()).status.success());
    assert!(run(&second, &reversed).status.success());
    let candidate = std::fs::read(&first).unwrap();
    assert_eq!(candidate, std::fs::read(&second).unwrap());
    assert_eq!(
        std::fs::metadata(&first).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert!(!run(&first, VPS.as_ref()).status.success());
    assert_eq!(candidate, std::fs::read(&first).unwrap());
}

#[test]
fn generate_rejects_bad_inputs_without_leaving_a_candidate() {
    let temp = tempfile::tempdir().unwrap();
    let candidate = temp.path().join("candidate.json");
    let invalid = temp.path().join("private-path.txt");
    std::fs::write(
        &invalid,
        "hysteria2://secret-password@quic.example.invalid:443?sni=quic.example.invalid&insecure=1",
    )
    .unwrap();
    let run = |template: &std::path::Path, input: &std::path::Path| {
        Command::new(env!("CARGO_BIN_EXE_skeen-sub"))
            .arg("generate")
            .arg(template)
            .arg("proxy")
            .arg(&candidate)
            .args(["mock-a", PLAIN, "vps"])
            .arg(input)
            .output()
            .unwrap()
    };
    let report = run(TEMPLATE.as_ref(), &invalid);
    assert!(!report.status.success());
    assert!(report.stdout.is_empty());
    let error = String::from_utf8(report.stderr).unwrap();
    assert!(!error.contains("secret-password"));
    assert!(!error.contains("private-path"));
    assert!(!candidate.exists());

    let template = temp.path().join("template.json");
    let json = std::fs::read_to_string(TEMPLATE).unwrap();
    std::fs::write(
        &template,
        json.replace("mock-a@ws.example.invalid:443", "missing"),
    )
    .unwrap();
    let report = run(&template, VPS.as_ref());
    assert!(!report.status.success());
    assert!(
        String::from_utf8(report.stderr)
            .unwrap()
            .contains("Selector default")
    );
    assert!(!candidate.exists());
}

#[test]
fn concurrent_generators_do_not_both_create_the_same_candidate() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("candidate.json");
    let spawn = || {
        Command::new(env!("CARGO_BIN_EXE_skeen-sub"))
            .args(["generate", TEMPLATE, "proxy"])
            .arg(&path)
            .args(["mock-a", PLAIN])
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap()
    };
    let first = spawn();
    let second = spawn();
    let outcomes = [first, second].map(|child| child.wait_with_output().unwrap().status.success());
    assert_ne!(outcomes[0], outcomes[1]);
    let config: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(
        config["outbounds"][0]["outbounds"][0],
        "mock-a@ws.example.invalid:443"
    );
}

#[test]
fn invalid_input_does_not_expose_subscription_secrets() {
    let output = Command::new(env!("CARGO_BIN_EXE_skeen-sub"))
        .args(["--help", "https://example.invalid/sub/private-token"])
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(error.contains("--help"));
    assert!(!error.contains("private-token"));
}
