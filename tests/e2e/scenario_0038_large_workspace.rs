//! Large-workspace behaviour [M5.6].
//!
//! The plan claims jired copes with projects of ten thousand issues and that a
//! dirty scan of a thousand files stays under a second. Claims like that are
//! usually wrong, so this measures them instead of asserting them by assumption.
//!
//! Ignored by default because it takes tens of seconds and writes thousands of
//! files. Run it with
//! `cargo test --test e2e large_workspace -- --ignored --nocapture`.

use crate::sandbox;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tempfile::TempDir;

/// How many issues the scale run uses.
///
/// Chosen so the run is a few tens of seconds rather than minutes; the numbers
/// scale linearly and are reported per operation, so a regression shows up as a
/// changed rate rather than a changed total.
const ISSUES: u32 = 2000;

fn generate(dir: &Path, count: u32) {
    generate_with(dir, count, false);
}

/// [`generate`], each issue carrying one attachment when `attached` — whose
/// content the fixture server does not have, so a download is a failure the
/// pull reports.
fn generate_with(dir: &Path, count: u32, attached: bool) {
    let mut issues = Vec::with_capacity(count as usize);
    for i in 1..=count {
        let attachment = if attached {
            json!([{
                "id": (50000 + i).to_string(),
                "filename": format!("screenshot-{i}.png"),
                "size": 180_000,
                "mimeType": "image/png",
                "created": "2026-01-01T09:00:00.000+0000",
                "author": {"displayName": "Scale User"},
                "content": format!("https://fixture.invalid/secure/attachment/{i}/s.png")
            }])
        } else {
            json!([])
        };
        issues.push(json!({
            "id": (10000 + i).to_string(),
            "key": format!("BIG-{i}"),
            "fields": {
                "summary": format!("Issue number {i} with a reasonably long summary line"),
                "issuetype": {"name": "Task"},
                "status": {"id": "1", "name": "To Do"},
                "priority": {"name": "Medium"},
                "labels": ["generated", "scale"],
                "components": [],
                "created": "2026-01-01T09:00:00.000+0000",
                "updated": format!(
                    "2026-08-{:02}T{:02}:00:00.000+0000",
                    1 + (i % 17),
                    i % 24
                ),
                "description": {
                    "type": "doc",
                    "version": 1,
                    "content": [{
                        "type": "paragraph",
                        "content": [{
                            "type": "text",
                            "text": format!(
                                "Body for issue {i}. It has a few sentences so the \
                                 conversion and hashing work is not trivial. \
                                 See BIG-{} for context.",
                                i.saturating_sub(1).max(1)
                            )
                        }]
                    }]
                },
                "subtasks": [],
                "comment": {"comments": []},
                "attachment": attachment
            }
        }));
    }
    std::fs::write(
        dir.join("issues.json"),
        serde_json::to_string(&issues).unwrap(),
    )
    .unwrap();

    for (name, body) in [
        (
            "myself.json",
            json!({"accountId": "u1", "displayName": "Scale User"}),
        ),
        (
            "serverInfo.json",
            json!({"version": "1001.0.0", "deploymentType": "Cloud"}),
        ),
        (
            "projects.json",
            json!([{"id": "1", "key": "BIG", "name": "Big"}]),
        ),
        (
            "fields.json",
            json!([{"id": "summary", "name": "Summary", "custom": false}]),
        ),
    ] {
        std::fs::write(dir.join(name), serde_json::to_string(&body).unwrap()).unwrap();
    }
}

struct Timed {
    label: &'static str,
    elapsed: Duration,
    doc: Value,
}

fn run(dir: &Path, fixtures: &Path, label: &'static str, args: &[&str]) -> Timed {
    let start = Instant::now();
    let out = sandbox::jired(&sandbox::process_home())
        .current_dir(dir)
        .env("JIRED_FIXTURES", fixtures)
        .env("JIRED_NO_KEYRING", "1")
        .env("JIRED_SECRET_KEY", "passphrase")
        .env("JIRED_URL", "https://fixture.invalid")
        .env("JIRED_EMAIL", "scale@example.invalid")
        .env("JIRED_TOKEN", "token")
        .env("JIRED_PROJECT", "BIG")
        .args(args)
        .args(["--json", "--no-input"])
        .output()
        .unwrap();
    let elapsed = start.elapsed();
    assert!(
        out.status.success(),
        "`jired {}` failed: {}",
        args.join(" "),
        String::from_utf8_lossy(&out.stderr)
    );
    Timed {
        label,
        elapsed,
        doc: serde_json::from_slice(&out.stdout).unwrap_or(Value::Null),
    }
}

/// The file of issue `number`, whose key jired pads with zeros in the name.
fn issue_path(dir: &Path, number: u32) -> PathBuf {
    let is_issue = |name: &str| {
        name.strip_prefix("BIG-")
            .and_then(|rest| rest.split_once(". "))
            .is_some_and(|(digits, _)| digits.parse() == Ok(number))
    };
    std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .find(|e| e.file_name().to_str().is_some_and(is_issue))
        .unwrap()
        .path()
}

fn db_size(dir: &Path) -> u64 {
    ["state.db", "state.db-wal", "session.db"]
        .iter()
        .filter_map(|n| std::fs::metadata(dir.join(".jired").join(n)).ok())
        .map(|m| m.len())
        .sum()
}

#[test]
#[ignore = "slow"]
fn a_large_workspace_stays_workable() {
    let dir = TempDir::new().unwrap();
    let fixtures: PathBuf = dir.path().join(".fixtures");
    std::fs::create_dir_all(&fixtures).unwrap();
    generate(&fixtures, ISSUES);

    let mut timings = Vec::new();
    timings.push(run(dir.path(), &fixtures, "init", &["init", "--no-pull"]));

    let pull = run(dir.path(), &fixtures, "pull (cold)", &["pull"]);
    assert_eq!(
        pull.doc["created"].as_array().unwrap().len(),
        ISSUES as usize,
        "every issue should have been written"
    );
    timings.push(pull);

    let repull = run(dir.path(), &fixtures, "pull (no changes)", &["pull"]);
    assert_eq!(repull.doc["unchanged"], ISSUES);
    assert_eq!(repull.doc["updated"].as_array().unwrap().len(), 0);
    timings.push(repull);

    timings.push(run(dir.path(), &fixtures, "status (clean)", &["status"]));
    timings.push(run(dir.path(), &fixtures, "diff (clean)", &["diff"]));

    let dirty = ISSUES / 10;
    for i in 1..=dirty {
        let path = issue_path(dir.path(), i);
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, text.replace("- scale", "- scale\n- touched")).unwrap();
    }

    let status = run(dir.path(), &fixtures, "status (10% dirty)", &["status"]);
    assert_eq!(
        status.doc["dirty"].as_array().unwrap().len(),
        dirty as usize
    );
    timings.push(status);

    timings.push(run(
        dir.path(),
        &fixtures,
        "push --dry-run (10% dirty)",
        &["push", "--dry-run"],
    ));

    #[expect(clippy::cast_precision_loss, reason = "printed with two decimals")]
    let bytes = db_size(dir.path()) as f64;
    println!("\n--- {ISSUES} issues ---");
    for t in &timings {
        println!(
            "{:<28} {:>7.2}s  ({:.1} ms/issue)",
            t.label,
            t.elapsed.as_secs_f64(),
            t.elapsed.as_secs_f64() * 1000.0 / f64::from(ISSUES)
        );
    }
    println!(
        "state.db + wal                {:>7.1} MiB ({:.2} KiB/issue)",
        bytes / f64::from(1 << 20),
        bytes / 1024.0 / f64::from(ISSUES)
    );

    // The plan says one second per thousand files; the rest is headroom (ADR-0070).
    let scan = timings
        .iter()
        .find(|t| t.label == "status (10% dirty)")
        .unwrap();
    let budget = Duration::from_secs_f64(4.0 * f64::from(ISSUES) / 1000.0);
    assert!(
        scan.elapsed < budget,
        "a dirty scan of {ISSUES} issues took {:.2}s, over the {:.2}s budget",
        scan.elapsed.as_secs_f64(),
        budget.as_secs_f64()
    );

    let repull = timings
        .iter()
        .find(|t| t.label == "pull (no changes)")
        .unwrap();
    assert!(
        repull.elapsed < Duration::from_secs_f64(10.0 * f64::from(ISSUES) / 1000.0),
        "an unchanged pull of {ISSUES} issues took {:.2}s",
        repull.elapsed.as_secs_f64()
    );
}

/// An attachless workspace costs no more to pull when every issue has an
/// attachment than when none has [M8.3]: no request, no folder, no stub.
#[test]
#[ignore = "slow"]
fn an_attachless_pull_does_not_grow_with_attachments() {
    let pull_of = |attached: bool| {
        let dir = TempDir::new().unwrap();
        let fixtures: PathBuf = dir.path().join(".fixtures");
        std::fs::create_dir_all(&fixtures).unwrap();
        generate_with(&fixtures, ISSUES, attached);
        run(
            dir.path(),
            &fixtures,
            "init",
            &["init", "--no-pull", "--attachless"],
        );
        let pull = run(dir.path(), &fixtures, "pull (cold)", &["pull"]);
        (dir, pull)
    };
    let (_, bare) = pull_of(false);
    let (dir, attached) = pull_of(true);

    assert!(
        // The project has no versions, which the pull also warns about (ADR-0070).
        attached.doc["warnings"]
            .as_array()
            .is_none_or(|w| w.iter().all(|w| !w.to_string().contains("download"))),
        "{}",
        attached.doc["warnings"]
    );
    let folders = std::fs::read_dir(dir.path())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(".BIG-"))
        .count();
    assert_eq!(folders, 0, "an attachless pull made attachment folders");

    let per_issue = |t: &Timed| t.elapsed.as_secs_f64() * 1000.0 / f64::from(ISSUES);
    println!(
        "\nattachless pull of {ISSUES} issues: {:.1} ms/issue without attachments, \
         {:.1} ms/issue with one each",
        per_issue(&bare),
        per_issue(&attached)
    );
    // Headroom for a noisy machine, not for a request per issue (ADR-0070).
    assert!(
        attached.elapsed < bare.elapsed * 2,
        "{:?} with attachments against {:?} without",
        attached.elapsed,
        bare.elapsed
    );
}
