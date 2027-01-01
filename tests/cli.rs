use std::process::Command;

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
