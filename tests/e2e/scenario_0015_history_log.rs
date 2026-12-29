use crate::workspace::Ws;
use serde_json::{json, Value};

#[test]
fn log_shows_the_changelog_newest_first_and_caches_it() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let report = ws.json(&["log", "PROJ-142"]);
    let entries = report["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 5);
    assert_eq!(entries[0]["id"], "70002", "newest first");
    assert_eq!(entries[0]["kind"], "change");
    assert_eq!(entries[0]["items"][0]["field"], "priority");
    let changes: Vec<&Value> = entries.iter().filter(|e| e["kind"] == "change").collect();
    assert_eq!(changes.len(), 2);
    assert_eq!(changes[1]["items"][0]["from"], "To Do");

    let out = ws
        .cmd(&["log", "PROJ-142", "--json"])
        .env_remove("JIRED_FIXTURES")
        .env("JIRED_FIXTURES", "")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "a cached changelog must not need the network: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let cached: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(cached["entries"].as_array().unwrap().len(), 5);
}

/// With no issue named, `log` reads like `git log`: one merged list over every
/// issue in the workspace, each entry saying which issue it belongs to.
#[test]
fn log_with_no_issue_covers_the_whole_workspace() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let report = ws.json(&["log"]);
    assert_eq!(report["scope"], "workspace");
    assert!(report["key"].is_null(), "no single issue was asked for");

    let entries = report["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 5);
    assert_eq!(entries[0]["key"], "PROJ-142");
    assert_eq!(entries[0]["id"], "70002", "newest first");
    assert_eq!(entries[0]["summary"], "Fix login flow", "what the key is");
    assert_eq!(entries.last().unwrap()["id"], "70001", "oldest last");

    let kinds: Vec<&str> = entries
        .iter()
        .map(|e| e["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["change", "worklog", "worklog", "comment", "change"]);
    let comment = entries.iter().find(|e| e["kind"] == "comment").unwrap();
    assert_eq!(comment["text"], "Repro confirmed on staging.");
    assert_eq!(comment["items"], json!([]));
    let worklog = entries.iter().find(|e| e["kind"] == "worklog").unwrap();
    assert!(worklog["time_spent"].is_string());

    let one = ws.json(&["log", "PROJ-142"]);
    assert_eq!(one["scope"], "issue");
    assert_eq!(one["key"], "PROJ-142");
    assert_eq!(one["entries"][0]["key"], "PROJ-142");
}

/// PROJ-143 and PROJ-150 have no history at all. An empty changelog is a real
/// answer, so the second run must not go back to the server to hear it again.
#[test]
fn log_over_the_workspace_is_offline_after_the_first_run() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    ws.json(&["log"]);

    let out = ws
        .cmd(&["log", "--json"])
        .env("JIRED_FIXTURES", "")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "a second workspace log must not need the network: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let cached: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(cached["entries"].as_array().unwrap().len(), 5);
}

/// The field report: a sprint history meant `jq '[.. | objects |
/// select(.field? == "Sprint")]'` over the timeline, which kept each change
/// and dropped the date it was made on. `--field` is the history of one field,
/// flat, each row carrying its issue, time and author.
#[test]
fn log_field_is_a_flat_history_of_the_fields_named() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let sprint = ws.json(&["log", "PROJ-142", "--field", "sprint"]);
    assert_eq!(sprint["schema"], "jired/log-field/1");
    assert_eq!(sprint["scope"], "issue");
    assert_eq!(sprint["total"], 1);
    let change = &sprint["changes"][0];
    assert_eq!(change["key"], "PROJ-142");
    assert_eq!(change["field"], "Sprint", "the changelog's own spelling");
    assert_eq!(change["from"], "Sprint 11");
    assert_eq!(change["to"], Value::Null);
    assert_eq!(change["author"], "Jane D");
    assert_eq!(change["created"], "2026-08-14T09:00:00Z");

    let two = ws.json(&["log", "--field", "STATUS,priority"]);
    assert_eq!(two["scope"], "workspace");
    let fields: Vec<&str> = two["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["field"].as_str().unwrap())
        .collect();
    assert_eq!(fields, ["priority", "status"]);
    let reversed = ws.json(&[
        "log",
        "--field",
        "status",
        "--field",
        "priority",
        "--reverse",
    ]);
    assert_eq!(reversed["changes"][0]["field"], "status");

    let out = ws
        .cmd(&["log", "PROJ-142", "--field", "status", "--color", "never"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().find(|l| l.contains("status:")).expect("a row");
    assert!(line.starts_with("PROJ-142"), "{text}");
    assert!(line.contains("Jane D"), "{text}");
    assert!(line.contains("status: To Do → In Progress"), "{text}");

    let none = ws.json(&["log", "PROJ-142", "--field", "Fix Version"]);
    assert_eq!(none["total"], 0);
}

#[test]
fn log_honours_the_limit() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let report = ws.json(&["log", "PROJ-142", "--limit", "1"]);
    assert_eq!(report["entries"].as_array().unwrap().len(), 1);
}

/// `--limit 1d` is a window, not a count: the fixture's history was recorded in
/// August 2026 and falls outside a day of any run, and inside a wide enough
/// span. The entries themselves are the same ones the count form shows.
#[test]
fn log_takes_a_span_as_a_limit() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let recent = ws.json(&["log", "PROJ-142", "--limit", "1d"]);
    assert_eq!(recent["scope"], "issue");
    assert!(
        recent["entries"].as_array().unwrap().is_empty(),
        "nothing was edited in the last day"
    );

    let ever = ws.json(&["log", "PROJ-142", "--limit", "999w"]);
    let entries = ever["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 5);
    assert_eq!(entries[0]["id"], "70002", "newest first, as ever");

    let out = ws
        .cmd(&["log", "PROJ-142", "--limit", "1d"])
        .output()
        .unwrap();
    let printed = String::from_utf8_lossy(&out.stdout);
    assert!(
        printed.contains("nothing happened in the last 1d"),
        "expected the window in the message, got: {printed}"
    );
}

/// A description change carries the whole old and new text on both sides. Put
/// through the `from → to` row it is a page of prose with an arrow somewhere in
/// it; as a diff it is the line that moved, with the paragraph around it shown
/// once. Short changes keep the row, which is what the row is good at.
#[test]
fn log_diffs_a_text_field_and_leaves_short_changes_alone() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let out = ws.cmd(&["log", "PROJ-142"]).output().unwrap();
    let printed = String::from_utf8_lossy(&out.stdout);

    assert!(
        printed.contains("-2. Log out") && printed.contains("+2. Wait five minutes"),
        "the edited line should be the only one signed:\n{printed}"
    );
    assert!(
        printed.contains(" 3. Log in again"),
        "the line after it is context:\n{printed}"
    );
    assert!(
        printed.contains("description") && printed.contains("+1") && printed.contains("-1"),
        "the field is headed with what it gained and lost:\n{printed}"
    );
    assert!(
        !printed.contains("1. Log in\n2. Log out\n3. Log in again → "),
        "the arrow row must not be used for prose:\n{printed}"
    );
    assert!(
        printed.contains("Medium → High") && printed.contains("To Do → In Progress"),
        "a status or a priority still reads as one line:\n{printed}"
    );

    let report = ws.json(&["log", "PROJ-142"]);
    let items = report["entries"][0]["items"].as_array().unwrap();
    let description = items.iter().find(|i| i["field"] == "description").unwrap();
    assert!(description["from"]
        .as_str()
        .unwrap()
        .contains("2. Log out\n3. Log in again"));
}

/// Each row says when, which issue, what the issue is and who did it; a field
/// that gained or lost a value says so with a sign rather than with `(none)`.
#[test]
fn log_rows_carry_the_issue_and_sign_one_sided_changes() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let out = ws.cmd(&["log"]).output().unwrap();
    let printed = String::from_utf8_lossy(&out.stdout);

    assert!(
        printed.contains("PROJ-142  Fix login flow"),
        "the key alone does not say what the issue is:\n{printed}"
    );
    assert!(
        printed.contains("(Ilya A)") && printed.contains("(Jane D)"),
        "who changed it is what a log is for:\n{printed}"
    );
    assert!(
        printed.contains("+labels: auth backend"),
        "a value where there was none is a `+`:\n{printed}"
    );
    assert!(
        printed.contains("-Sprint: Sprint 11"),
        "a value taken away is a `-`:\n{printed}"
    );
    assert!(
        !printed.contains("(none)"),
        "which is the point of the signs:\n{printed}"
    );
}

/// Jira's changelog records field changes and nothing else. A comment posted
/// and time booked are as much of the issue's history, and jired already has
/// both in the snapshot, so they belong on the same timeline.
#[test]
fn log_merges_comments_and_worklogs_into_the_timeline() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let out = ws.cmd(&["log", "PROJ-142"]).output().unwrap();
    let printed = String::from_utf8_lossy(&out.stdout);

    assert!(
        printed.contains("+comment: Repro confirmed on staging."),
        "a comment is part of what happened:\n{printed}"
    );
    assert!(
        printed.contains("+worklog: 2h 30m — Chased the redirect loop."),
        "so is time booked, with the note it was booked with:\n{printed}"
    );
    let comment = printed.find("+comment:").expect("a comment");
    let status = printed.find("status: To Do").expect("the status change");
    let priority = printed
        .find("priority: Medium")
        .expect("the priority change");
    assert!(
        priority < comment && comment < status,
        "one timeline, newest first:\n{printed}"
    );
}

/// A blank line means "the next block starts here" and nothing else, so a block
/// of six rows is as easy to see as a block of one — and a description with a
/// blank paragraph in it does not split its own block in two.
#[test]
fn log_entries_are_separated_by_a_blank_line_and_nothing_else_is() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let out = ws.cmd(&["log"]).output().unwrap();
    let printed = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<&str> = printed.lines().collect();

    assert_eq!(
        lines.iter().filter(|l| l.trim().is_empty()).count(),
        1,
        "expected one blank line per block boundary:\n{printed}"
    );
    for (i, line) in lines.iter().enumerate() {
        if line.trim().is_empty() {
            assert!(
                lines[i + 1].starts_with(char::is_numeric),
                "a blank line must be followed by a block, got: {}",
                lines[i + 1]
            );
        }
    }
    assert!(
        printed.contains("    │") && printed.contains("│ -2. Log out"),
        "quoted text is marked as quoted:\n{printed}"
    );
}

/// Jira records a transition, the comment explaining it and the time booked
/// against it as three separate things. Printing three identical headings makes
/// one person's afternoon look like three, so neighbouring events by the same
/// person on the same issue share a heading — and the heading says the span
/// they covered rather than picking the newest and calling it the moment.
#[test]
fn log_gives_one_hand_on_one_issue_a_single_heading() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let out = ws
        .cmd(&["log", "PROJ-142"])
        .env("TZ", "UTC")
        .output()
        .unwrap();
    let printed = String::from_utf8_lossy(&out.stdout);

    // The time column pads short headings, so the row is matched in pieces (ADR-0048).
    assert!(
        printed.contains("08-16 09:05–12:03")
            && printed.contains("PROJ-142  Fix login flow  (Ilya A)"),
        "one heading over the pair, spanning both:\n{printed}"
    );
    assert!(
        printed.contains("08-14 09:00–08-15 11:30  PROJ-142  Fix login flow  (Jane D)"),
        "a block that is not one afternoon must not read as one:\n{printed}"
    );
    assert_eq!(
        printed.matches("PROJ-142").count(),
        2,
        "five events, two hands, two headings:\n{printed}"
    );
    let order = [
        "priority: Medium",
        "+worklog: 1h",
        "+comment:",
        "status: To Do",
    ];
    let mut cursor = 0;
    for row in order {
        let found = printed[cursor..]
            .find(row)
            .unwrap_or_else(|| panic!("{row} missing after byte {cursor}:\n{printed}"));
        cursor += found;
    }

    let report = ws.json(&["log", "PROJ-142"]);
    assert_eq!(report["entries"].as_array().unwrap().len(), 5);
}

/// `--links` into a pipe cannot rely on an escape sequence nobody will render,
/// so it prints the URL. On a terminal the key itself carries it.
#[test]
fn log_links_print_a_url_when_nothing_can_click_them() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let plain = String::from_utf8_lossy(&ws.cmd(&["log"]).output().unwrap().stdout).into_owned();
    assert!(!plain.contains("browse/PROJ-142"), "not without --links");

    let linked =
        String::from_utf8_lossy(&ws.cmd(&["log", "--links"]).output().unwrap().stdout).into_owned();
    assert!(
        linked.contains("https://fixture.invalid/browse/PROJ-142"),
        "expected the URL in a piped log, got:\n{linked}"
    );
    assert!(
        !linked.contains("\x1b]8;;"),
        "and no hyperlink escapes into a pipe:\n{linked:?}"
    );
}

#[test]
fn log_refuses_a_limit_that_is_neither_a_count_nor_a_span() {
    let ws = Ws::new();
    ws.init();
    let out = ws.cmd(&["log", "--limit", "1x"]).output().unwrap();
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("neither a count nor a span"),
        "the error should say what a limit may look like"
    );
}

#[test]
fn log_on_an_unknown_issue_is_a_usage_error() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let err = ws.json_err(&["log", "PROJ-999"], 2);
    assert_eq!(err["kind"], "usage");
}
