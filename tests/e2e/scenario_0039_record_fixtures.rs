use crate::sandbox;
use crate::workspace::repo_root;
use serde_json::Value;
use std::path::Path;
use tempfile::TempDir;

/// `jired-record` against the Cloud fixtures instead of a live server.
fn record(dir: &Path, args: &[&str]) -> std::process::Output {
    sandbox::program("jired-record", &sandbox::process_home())
        .current_dir(dir)
        .env("JIRED_FIXTURES", repo_root().join("tests/fixtures/cloud"))
        .env("JIRED_URL", "https://fixture.invalid")
        .env("JIRED_EMAIL", "ilya@example.invalid")
        .env("JIRED_TOKEN", "fixture-token")
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn the_document_names_the_files_that_were_written() {
    let dir = TempDir::new().unwrap();
    let out = record(
        dir.path(),
        &["--project", "PROJ", "--out", "recorded", "--json"],
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success() && stderr.is_empty(), "{stderr}");

    let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
    let schema = std::fs::read_to_string(repo_root().join("schemas/record.json")).unwrap();
    let schema: Value = serde_json::from_str(&schema).unwrap();
    jsonschema::validate(&schema, &doc).unwrap_or_else(|e| panic!("{e}\n{doc:#}"));

    let files = doc["files"].as_array().unwrap();
    assert!(files.contains(&"issues.json".into()), "{doc:#}");
    for name in files {
        let path = dir.path().join("recorded").join(name.as_str().unwrap());
        let text = std::fs::read_to_string(path).unwrap();
        serde_json::from_str::<Value>(&text).unwrap();
    }
    assert!(doc["issues"].as_u64().unwrap() > 0, "{doc:#}");
}

#[test]
fn a_recording_needs_a_project_or_a_query() {
    let dir = TempDir::new().unwrap();
    let out = record(dir.path(), &["--json"]);
    assert_eq!(out.status.code(), Some(2));
    let error: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(error["schema"], "jired/error/1");

    let out = record(dir.path(), &["--limit", "many"]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}
