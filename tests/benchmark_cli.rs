use std::{path::PathBuf, process::Command};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}
fn command() -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_sci-resolve"));
    // Frozen and imported evaluation must work even when curl/gh are unavailable.
    c.current_dir(root()).env("PATH", "");
    c
}

#[test]
fn shipped_corpus_is_evaluated_without_network_programs() {
    let output = command().args(["benchmark", "--frozen"]).output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["execution"]["mode"], "frozen");
    assert_eq!(report["execution"]["network_requests"], 0);
    assert_eq!(report["known_positive_edges"], 10);
    assert_eq!(report["recovered_positive_edges"], 5);
    assert_eq!(report["errored_cases"], 0);
}

#[test]
fn missing_deeper_fixtures_are_an_incomplete_report_and_failure_exit() {
    let output = command()
        .args(["benchmark", "--frozen", "--depth", "1"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["incomplete"], true);
    assert_eq!(report["execution"]["network_requests"], 0);
    assert!(report["errored_cases"].as_u64().unwrap() > 0);
    assert!(String::from_utf8_lossy(&output.stdout).contains("missing frozen fixture"));
}

#[test]
fn empty_import_does_not_need_fixtures_or_network() {
    let dir = std::env::temp_dir().join(format!("sci-resolve-empty-import-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let corpus = dir.join("cases.jsonl");
    let predictions = dir.join("predictions.jsonl");
    std::fs::copy(root().join("benchmark/cases.jsonl"), &corpus).unwrap();
    std::fs::write(&predictions, "").unwrap();
    let output = command()
        .arg("benchmark")
        .arg(&corpus)
        .arg("--predictions")
        .arg(&predictions)
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["execution"]["network_requests"], 0);
    assert_eq!(report["recovered_positive_edges"], 0);
    assert!(report["precision_adjudicated"].is_null());
}

#[test]
fn incompatible_modes_are_rejected_before_fetching() {
    let output = command()
        .args(["benchmark", "--live", "--frozen"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("choose exactly one"));
}
