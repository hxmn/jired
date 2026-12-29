use crate::workspace::{Ws, ISSUE_FILE};
use serde_json::{json, Value};

/// `status` counted new comments and nothing else, so editing one already on
/// the server left the workspace looking clean while `push` went on planning
/// the `update_comment` for it. Nobody reads a diff for work they have been
/// told they do not have.
#[test]
fn editing_a_comment_already_on_the_server_is_reported_as_dirty() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let text = ws
        .read(ISSUE_FILE)
        .replace("Repro confirmed on staging.", "Repro confirmed on prod.");
    ws.write(ISSUE_FILE, &text);

    let dirty = &ws.json(&["status"])["dirty"][0];
    assert_eq!(dirty["key"], "PROJ-142");
    assert!(
        dirty["fields"]
            .as_array()
            .unwrap()
            .contains(&Value::from("comments")),
        "{dirty}"
    );

    let ops = ws.json(&["push", "PROJ-142"])["results"][0]["ops"]
        .as_array()
        .unwrap()
        .clone();
    assert!(ops.iter().any(|o| o["kind"] == "update_comment"), "{ops:?}");
    assert_eq!(ws.json(&["status"])["dirty"], json!([]));
}

/// With no issue named `comment` searches for one, which needs a terminal to
/// draw the list on. Without one it says what to type, rather than clap's
/// "required arguments were not provided".
#[test]
fn comment_with_nothing_named_and_no_terminal_says_to_name_one() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let err = ws.json_err(&["comment"], 7);
    assert_eq!(err["kind"], "missing_value");
    assert!(err["hint"].as_str().unwrap().contains("PROJ-142"), "{err}");

    let err = ws.json_err(&["comment", "-m", "on it"], 7);
    assert_eq!(err["kind"], "missing_value");
}

#[test]
fn comment_stages_a_new_comment_that_push_then_creates() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let report = ws.json(&["comment", "PROJ-142", "-m", "Rotated the cert."]);
    assert_eq!(report["key"], "PROJ-142");
    assert_eq!(report["pushed"], false);

    let file = ws.read(ISSUE_FILE);
    assert!(file.contains("### [new]"), "{file}");
    assert!(file.contains("Rotated the cert."));

    let status = ws.json(&["status"]);
    assert!(status["dirty"][0]["fields"]
        .as_array()
        .unwrap()
        .contains(&Value::from("comments")));

    let push = ws.json(&["push"]);
    let ops = push["results"][0]["ops"].as_array().unwrap();
    assert!(ops
        .iter()
        .any(|o| o["kind"] == "create_comment" && o["status"] == "done"));

    let after = ws.read(ISSUE_FILE);
    assert!(
        !after.contains("### [new]"),
        "the placeholder must be replaced"
    );
    assert!(after.contains("Rotated the cert."));
}

#[test]
fn comment_with_push_sends_immediately() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let report = ws.json(&["comment", "PROJ-142", "-m", "Sent now.", "--push"]);
    assert_eq!(report["pushed"], true);
    assert_eq!(report["push"]["results"][0]["ok"], true);

    assert_eq!(ws.json(&["status"])["dirty"], json!([]));
}

#[test]
fn commenting_on_an_unknown_issue_is_a_usage_error() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let err = ws.json_err(&["comment", "PROJ-999", "-m", "x"], 2);
    assert_eq!(err["kind"], "usage");
    assert_eq!(err["details"]["issue"], "PROJ-999");
}

#[test]
fn logwork_stages_time_that_push_then_books() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let report = ws.json(&[
        "logwork",
        "PROJ-142",
        "2h 30m",
        "-m",
        "Traced the redirect loop.",
        "--started",
        "2026-08-20T09:00:00Z",
    ]);
    assert_eq!(report["key"], "PROJ-142");
    assert_eq!(report["time_spent"], "2h 30m");
    assert_eq!(report["started"], "2026-08-20T09:00:00Z");
    assert_eq!(report["pushed"], false);

    let file = ws.read(ISSUE_FILE);
    assert!(
        file.contains("### [new] 2h 30m — 2026-08-20T09:00:00Z"),
        "{file}"
    );
    assert!(file.contains("Traced the redirect loop."));

    let status = ws.json(&["status"]);
    assert!(status["dirty"][0]["fields"]
        .as_array()
        .unwrap()
        .contains(&Value::from("worklogs")));

    let push = ws.json(&["push"]);
    let ops = push["results"][0]["ops"].as_array().unwrap();
    let booked = ops
        .iter()
        .find(|o| o["kind"] == "create_worklog")
        .unwrap_or_else(|| panic!("no create_worklog op in {ops:?}"));
    assert_eq!(booked["status"], "done");

    let after = ws.read(ISSUE_FILE);
    assert!(
        !after.contains("### [new]"),
        "the placeholder must be replaced:\n{after}"
    );
    assert!(after.contains("2h 30m — Fixture User"), "{after}");
    assert_eq!(ws.json(&["status"])["dirty"], json!([]));
}

#[test]
fn logwork_with_push_sends_immediately() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let report = ws.json(&["logwork", "PROJ-142", "45m", "--push"]);
    assert_eq!(report["pushed"], true);
    assert_eq!(report["push"]["results"][0]["ok"], true);

    assert_eq!(ws.json(&["status"])["dirty"], json!([]));
}

/// A duration Jira would reject costs nothing to catch here, and catching it
/// later would take the field edits planned alongside it down too.
#[test]
fn a_duration_that_is_not_one_is_refused_before_anything_is_written() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let before = ws.read(ISSUE_FILE);
    let err = ws.json_err(&["logwork", "PROJ-142", "a while"], 2);
    assert_eq!(err["kind"], "usage");
    assert!(err["hint"].as_str().unwrap().contains("2h 30m"), "{err}");
    assert_eq!(ws.read(ISSUE_FILE), before, "nothing may have been written");

    ws.json_err(&["logwork", "PROJ-142", "90"], 2);
}

/// Time booked on the server is the file's to edit, and push carries the whole
/// entry — duration, start time and note — not just the note.
#[test]
fn editing_a_booked_worklog_sends_the_whole_entry() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let text = ws
        .read(ISSUE_FILE)
        .replace("### [w-10500] 2h 30m", "### [w-10500] 3h");
    ws.write(ISSUE_FILE, &text);

    let push = ws.json(&["push"]);
    let ops = push["results"][0]["ops"].as_array().unwrap();
    assert!(
        ops.iter()
            .any(|o| o["kind"] == "update_worklog" && o["status"] == "done"),
        "{ops:?}"
    );
    assert!(ws.read(ISSUE_FILE).contains("### [w-10500] 3h"));
}

/// Deleting time somebody booked cannot be undone from the working copy, so it
/// takes the same explicit opt-in a comment does.
#[test]
fn removing_a_worklog_is_reported_rather_than_deleted_by_default() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let text = ws.read(ISSUE_FILE);
    let (before, _) = text.split_once("### [w-10500]").unwrap();
    let (_, after) = text.split_once("### [w-10501]").unwrap();
    ws.write(ISSUE_FILE, &format!("{before}### [w-10501]{after}"));

    let push = ws.json(&["push"]);
    let warnings = push["warnings"].as_array().unwrap();
    assert!(
        warnings
            .iter()
            .any(|w| w.as_str().unwrap().contains("--allow-worklog-delete")),
        "{warnings:?}"
    );
    assert!(
        push["results"].as_array().unwrap().is_empty(),
        "nothing may have been sent: {push}"
    );

    let push = ws.json(&["push", "--allow-worklog-delete"]);
    let ops = push["results"][0]["ops"].as_array().unwrap();
    assert!(
        ops.iter()
            .any(|o| o["kind"] == "delete_worklog" && o["status"] == "done"),
        "{ops:?}"
    );
    assert!(!ws.read(ISSUE_FILE).contains("### [w-10500]"));
}

/// The two values can be asked for, so leaving them off is not a parse error:
/// with no terminal to ask on it is exit 7 naming them, the same rung `create`
/// lands on.
#[test]
fn logwork_with_nothing_to_go_on_asks_rather_than_failing_to_parse() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    for args in [vec!["logwork"], vec!["logwork", "PROJ-142"]] {
        let err = ws.json_err(&args, 7);
        assert_eq!(err["kind"], "missing_value");
        assert!(
            err["hint"].as_str().unwrap().contains("in a terminal"),
            "{err}"
        );
    }

    let err = ws.json_err(&["logwork", "-i", "PROJ-142", "1h"], 7);
    assert!(err["message"].as_str().unwrap().contains("--interactive"));
}

#[test]
fn logging_work_on_an_unknown_issue_is_a_usage_error() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let err = ws.json_err(&["logwork", "PROJ-999", "1h"], 2);
    assert_eq!(err["kind"], "usage");
    assert_eq!(err["details"]["issue"], "PROJ-999");
}

/// A start time with no zone means the one the reader was just shown; one that
/// names its zone is kept in the words it was written in. Either way what
/// reaches Jira is the same instant.
// Windows takes its zone from the system, not from `TZ` (SPEC-0014).
#[cfg(not(windows))]
#[test]
fn a_worklog_start_time_is_read_in_the_readers_timezone() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let booked = ws
        .cmd(&[
            "logwork",
            "PROJ-142",
            "2h",
            "--started",
            "2026-08-21 09:00",
            "--json",
        ])
        .env("TZ", "Asia/Tokyo")
        .output()
        .expect("run");
    let doc: Value = serde_json::from_slice(&booked.stdout).unwrap();
    assert_eq!(
        doc["started"], "2026-08-21T09:00:00+09:00",
        "read in the reader's zone, and written down with it spelled out"
    );

    let push = ws.json(&["push", "--dry-run"]);
    let sent = push.to_string();
    assert!(
        sent.contains("2026-08-21T00:00:00.000+0000"),
        "the worklog should reach Jira as one instant: {sent}"
    );
}
