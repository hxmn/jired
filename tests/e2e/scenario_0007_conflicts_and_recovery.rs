use crate::workspace::{conflicted, for_each_deployment, journaled, Deployment, Ws, ISSUE_FILE};
use serde_json::{json, Value};

/// A merging pull: the summary conflicts in the frontmatter and a line of
/// the description conflicts in the body, so both kinds are recorded.
fn merged_with_markers(ws: &Ws) {
    let text = ws
        .read(ISSUE_FILE)
        .replace("summary: Fix login flow", "summary: Ours")
        .replace("Steps to reproduce are below.", "Our steps.");
    ws.write(ISSUE_FILE, &text);
    ws.mutate_remote("PROJ-142", |issue| {
        issue["fields"]["summary"] = "Theirs".into();
        let content = issue["fields"]["description"]["content"]
            .as_array_mut()
            .unwrap();
        content[2]["content"][0]["text"] = "Their steps.".into();
    });
    let out = ws
        .cmd(&["pull", "--strategy", "merge", "--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(5), "the setup must conflict");
}

#[test]
fn push_refuses_a_stale_issue_with_exit_5() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let text = ws
        .read(ISSUE_FILE)
        .replace("summary: Fix login flow", "summary: Local rename");
    ws.write(ISSUE_FILE, &text);

    ws.mutate_remote("PROJ-142", |issue| {
        issue["fields"]["priority"] = serde_json::json!({ "name": "Low" });
    });

    let out = ws.cmd(&["push", "--json"]).output().unwrap();
    assert_eq!(out.status.code(), Some(5));

    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["stale"][0], "PROJ-142");
    assert_eq!(report["summary"]["stale"][0], "PROJ-142");
    assert_eq!(report["summary"]["ok"], 0);
    assert_eq!(report["summary"]["failed"], 1);
    assert_eq!(report["results"][0]["ok"], false);
    assert_eq!(report["results"][0]["error_kind"], "conflict");
    assert_eq!(report["results"][0]["ops"][0]["status"], "skipped");

    assert!(ws.read(ISSUE_FILE).contains("summary: Local rename"));
}

/// Jira reports `updated` to the millisecond; the snapshot keeps whole seconds.
/// The same instant spelled two ways used to read as "the server changed",
/// refusing every push against an untouched issue — and `pull` could not clear
/// it, because snapshot and server really did agree.
#[test]
fn an_issue_the_server_has_not_touched_is_not_refused_as_stale() {
    let ws = Ws::new();
    ws.init();
    let stamp = ws.touch_remote_with_millis("PROJ-142");
    ws.json(&["pull"]);

    let file = ws.read(ISSUE_FILE);
    assert!(
        file.contains(&format!("base_updated: {}", stamp.replace(".480Z", "Z"))),
        "the snapshot should hold the truncated stamp:\n{file}"
    );

    let text = file.replace("sprint: Sprint 42", "sprint: Sprint 43");
    ws.write(ISSUE_FILE, &text);

    let report = ws.json(&["push"]);
    assert!(
        report["stale"].as_array().unwrap().is_empty(),
        "nothing on the server moved: {report}"
    );
    assert_eq!(report["results"][0]["ok"], true, "{report}");
    assert_eq!(report["results"][0]["ops"][0]["kind"], "move_sprint");
    assert_eq!(report["results"][0]["ops"][0]["status"], "done");
}

/// The two timestamps are checked against `jired.base_updated` in the file,
/// which is UTC, so the message has to name one instant rather than leave the
/// reader subtracting an offset it never printed.
#[test]
fn the_stale_message_names_the_zone_its_timestamps_are_in() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let text = ws
        .read(ISSUE_FILE)
        .replace("summary: Fix login flow", "summary: Local rename");
    ws.write(ISSUE_FILE, &text);
    ws.mutate_remote("PROJ-142", |issue| {
        issue["fields"]["priority"] = serde_json::json!({ "name": "Low" });
    });

    let report = ws.json_code(&["push"], 5);
    let message = report["results"][0]["error"].as_str().unwrap();
    let zoned = |stamp: &str| {
        stamp.ends_with('Z') || stamp.chars().skip(10).any(|c| matches!(c, '+' | '-'))
    };
    for stamp in message.split_whitespace().filter(|w| w.contains('T')) {
        assert!(zoned(stamp), "`{stamp}` names no timezone in: {message}");
    }
    assert_eq!(
        message
            .split_whitespace()
            .filter(|w| w.contains('T'))
            .count(),
        2,
        "both timestamps are in the message: {message}"
    );
}

#[test]
fn a_field_changed_on_both_sides_makes_pull_exit_5_and_write_nothing() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let text = ws
        .read(ISSUE_FILE)
        .replace("summary: Fix login flow", "summary: Ours");
    ws.write(ISSUE_FILE, &text);
    let before = ws.read(ISSUE_FILE);

    ws.mutate_remote("PROJ-142", |issue| {
        issue["fields"]["summary"] = "Theirs".into();
    });

    let out = ws.cmd(&["pull", "--json"]).output().unwrap();
    assert_eq!(out.status.code(), Some(5));

    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    let conflicts = report["conflicts"].as_array().unwrap();
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0]["key"], "PROJ-142");
    assert!(conflicts[0]["fields"]
        .as_array()
        .unwrap()
        .contains(&Value::from("summary")));

    assert_eq!(
        before,
        ws.read(ISSUE_FILE),
        "an aborted pull must write nothing"
    );
    assert_eq!(report["updated"], json!([]));
}

#[test]
fn a_non_conflicting_remote_change_merges_into_a_dirty_file() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let text = ws
        .read(ISSUE_FILE)
        .replace("- backend\n", "- backend\n- local-only\n");
    ws.write(ISSUE_FILE, &text);

    ws.mutate_remote("PROJ-142", |issue| {
        issue["fields"]["priority"] = serde_json::json!({ "name": "Lowest" });
    });

    let report = ws.json(&["pull"]);
    assert!(
        report["conflicts"].as_array().unwrap().is_empty(),
        "disjoint edits must not conflict: {report}"
    );

    let after = ws.read(ISSUE_FILE);
    assert!(after.contains("- local-only"), "the local edit survived");
    assert!(
        after.contains("priority: Lowest"),
        "the remote edit applied"
    );
}

#[test]
fn strategy_merge_writes_conflict_markers() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let text = ws
        .read(ISSUE_FILE)
        .replace("Steps to reproduce are below.", "Our version of the steps.");
    ws.write(ISSUE_FILE, &text);

    ws.mutate_remote("PROJ-142", |issue| {
        let content = issue["fields"]["description"]["content"]
            .as_array_mut()
            .unwrap();
        content[2]["content"][0]["text"] = "Their version of the steps.".into();
    });

    let out = ws
        .cmd(&["pull", "--strategy", "merge", "--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(5));

    let after = ws.read(ISSUE_FILE);
    assert!(after.contains("<<<<<<< LOCAL"), "{after}");
    assert!(after.contains("Our version of the steps."));
    assert!(after.contains("======="));
    assert!(after.contains("Their version of the steps."));
    assert!(after.contains(">>>>>>> REMOTE (PROJ-142@"));
}

#[test]
fn concurrent_invocations_are_serialized_by_the_lock() {
    let ws = Ws::new();
    ws.init();

    let lock_path = ws.path().join(".jired/lock");
    let file = std::fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(&lock_path)
        .unwrap();
    file.try_lock().unwrap();

    let err = ws.json_err(&["fetch"], 8);
    assert_eq!(err["kind"], "locked");

    file.unlock().unwrap();
    ws.json(&["fetch"]);
}

#[test]
fn an_interrupted_push_is_replayed_by_resume() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    // A rejected update leaves the journal as a crash would (ADR-0045).
    let faults = serde_json::json!({
        "PUT /issue/PROJ-142": { "kind": "generic", "message": "boom" }
    });
    std::fs::write(
        ws.fixtures.join("faults.json"),
        serde_json::to_string_pretty(&faults).unwrap(),
    )
    .unwrap();

    let text = ws
        .read(ISSUE_FILE)
        .replace("summary: Fix login flow", "summary: Retried");
    ws.write(ISSUE_FILE, &text);

    let out = ws.cmd(&["push", "--json"]).output().unwrap();
    assert_eq!(out.status.code(), Some(1), "the push must report failure");

    let status = ws.json(&["status"]);
    let pending = status["pending_ops"].as_array().unwrap();
    assert_eq!(pending.len(), 1, "the journal records the unfinished work");
    assert_eq!(pending[0]["status"], "failed");
    assert_eq!(
        status["dirty"].as_array().unwrap().len(),
        1,
        "base must not advance for a failed push"
    );

    std::fs::remove_file(ws.fixtures.join("faults.json")).unwrap();
    let report = ws.json(&["push", "--resume"]);
    assert_eq!(report["results"][0]["key"], "PROJ-142");
    assert_eq!(report["results"][0]["ok"], true);

    let status = ws.json(&["status"]);
    assert_eq!(status["dirty"], json!([]));
    assert_eq!(status["pending_ops"], json!([]));

    assert!(!ws.path().join(ISSUE_FILE).exists());
    assert!(ws
        .read("PROJ-0142. Retried.md")
        .contains("summary: Retried"));
}

/// A comment the server made before a later operation failed is in Jira,
/// and the file has to say so: left `[new]`, the pull that the stale push
/// sent the user to kept it beside the server's copy, and the next push
/// posted it again.
#[test]
fn a_comment_made_before_a_failure_is_not_posted_again() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    ws.write_fixture(
        "faults.json",
        &serde_json::json!({
            "POST /issue/PROJ-142/worklog": { "kind": "generic", "message": "boom" }
        }),
    );
    let text = ws
        .read(ISSUE_FILE)
        .replace("## Comments\n", "## Comments\n\n### [new]\n\nOn it.\n")
        .replace(
            "## Worklogs\n",
            "## Worklogs\n\n### [new] 1h\n\nTraced it.\n",
        );
    ws.write(ISSUE_FILE, &text);

    let report = ws.json_code(&["push"], 1);
    let ops = report["results"][0]["ops"].as_array().unwrap();
    assert!(
        ops.iter()
            .any(|o| o["kind"] == "create_comment" && o["status"] == "done"),
        "{report}"
    );
    let file = ws.read(ISSUE_FILE);
    assert!(!file.contains("### [new]\n\nOn it."), "{file}");
    assert!(
        file.contains("### [new] 1h"),
        "the worklog was not made:\n{file}"
    );

    std::fs::remove_file(ws.fixtures.join("faults.json")).unwrap();
    ws.json(&["pull"]);
    let (report, calls) = journaled(&ws, &["push"]);
    assert_eq!(report["summary"]["failed"], 0, "{report}");
    let posted: Vec<_> = calls
        .iter()
        .filter(|c| c["method"] == "POST" && c["path"] == "/issue/PROJ-142/comment")
        .collect();
    assert!(posted.is_empty(), "the comment went out again: {posted:?}");
    assert!(
        calls.iter().any(|c| c["path"] == "/issue/PROJ-142/worklog"),
        "{calls:?}"
    );

    let file = ws.read(ISSUE_FILE);
    assert_eq!(file.matches("On it.").count(), 1, "{file}");
    assert!(!file.contains("### [new]"), "{file}");
}

/// `state.db` is a cache, and its hints say to delete it; what it knew about
/// the files has to come back from the files. An edit made before it went
/// was replaced by the server's copy on the next pull, with no conflict.
#[test]
fn a_rebuilt_state_db_does_not_cost_an_edit() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let edited = ws.read(ISSUE_FILE).replace(
        "Steps to reproduce are below.",
        "Steps to reproduce are below; see the IdP log.",
    );
    assert_ne!(edited, ws.read(ISSUE_FILE));
    ws.write(ISSUE_FILE, &edited);
    std::fs::remove_file(ws.path().join(".jired/state.db")).unwrap();
    ws.json(&["fetch"]);

    let report = ws.json_code(&["pull"], 5);
    assert_eq!(report["conflicts"][0]["key"], "PROJ-142", "{report}");
    assert_eq!(ws.read(ISSUE_FILE), edited, "the edit was overwritten");
    assert_eq!(ws.json(&["status"])["dirty"], json!([]));

    ws.json(&["pull", "--strategy", "ours"]);
    assert!(ws.read(ISSUE_FILE).contains("see the IdP log"));
    let status = ws.json(&["status"]);
    assert_eq!(status["dirty"][0]["key"], "PROJ-142", "{status}");
}

/// A merge that kept a local value writes a file that is not the server's
/// copy, and the file says so: a rebuilt `state.db` cannot.
#[test]
fn a_file_a_merge_kept_an_edit_in_reads_as_edited() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let edited = ws
        .read(ISSUE_FILE)
        .replace("priority: High", "priority: Low");
    assert_ne!(edited, ws.read(ISSUE_FILE));
    ws.write(ISSUE_FILE, &edited);
    ws.mutate_remote("PROJ-142", |issue| {
        issue["fields"]["summary"] = "Fix login flow".into();
        issue["fields"]["labels"] = serde_json::json!(["from-server"]);
    });
    ws.json(&["pull"]);
    assert!(ws.read(ISSUE_FILE).contains("priority: Low"));

    std::fs::remove_file(ws.path().join(".jired/state.db")).unwrap();
    ws.json(&["fetch"]);
    ws.json_code(&["pull"], 5);
    assert!(ws.read(ISSUE_FILE).contains("priority: Low"));
}

/// A locally created issue is its file and a row; with the row gone it was
/// invisible to `status` and `push`.
#[test]
fn a_new_issue_survives_a_rebuilt_state_db() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let created = ws.json(&["create", "--summary", "Audit the SSO config"]);
    let temp_key = created["key"].as_str().unwrap().to_string();
    std::fs::remove_file(ws.path().join(".jired/state.db")).unwrap();
    ws.json(&["fetch"]);

    let status = ws.json(&["status"]);
    assert_eq!(status["new_issues"][0]["key"], temp_key, "{status}");
    let push = ws.json(&["push", &temp_key]);
    assert_eq!(push["results"][0]["ok"], true, "{push}");
    assert!(push["results"][0]["new_key"]
        .as_str()
        .unwrap()
        .starts_with("PROJ-"));
}

#[test]
fn resume_with_nothing_pending_is_a_no_op() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let report = ws.json(&["push", "--resume"]);
    assert_eq!(report["results"], json!([]));
}

#[test]
fn a_conflict_aborts_the_pull_on_both_deployments() {
    for_each_deployment(|ws| {
        let file = ws.issue_file();
        let text = ws
            .read(file)
            .replace("priority: High\n", "priority: Lowest\n")
            .replace("priority: Medium\n", "priority: Lowest\n");
        ws.write(file, &text);
        let before = ws.read(file);

        ws.mutate_remote(ws.deployment.key(), |issue| {
            issue["fields"]["priority"] = serde_json::json!({ "name": "Highest" });
        });

        let out = ws.cmd(&["pull", "--json"]).output().unwrap();
        assert_eq!(out.status.code(), Some(5), "{:?}", ws.deployment);
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["conflicts"][0]["key"], ws.deployment.key());
        assert_eq!(before, ws.read(file), "an aborted pull must write nothing");
    });
}

/// A failed push leaves its journal for `--resume`; a retry re-plans the same
/// work from the same working copy. The retry's journal has to *replace* the
/// old one — appending gave every attempt a fresh set of byte-identical
/// `failed` rows for `status` to report, multiplying one stuck operation into
/// a pile.
#[test]
fn a_retried_failure_replaces_its_journal_rather_than_duplicating_it() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.write_fixture(
        "ignored.json",
        &serde_json::json!(["PUT /issue/DC-77/assignee"]),
    );
    ws.write_fixture(
        "users.json",
        &serde_json::json!([{"id": "jane", "display_name": "Jane D"}]),
    );
    ws.init();
    ws.json(&["pull"]);
    ws.json(&["assign", "DC-77", "--user", "jane"]);

    ws.json_code(&["push"], 10);
    ws.json_code(&["push"], 10);

    let ops = ws.json(&["status"])["pending_ops"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(
        ops.len(),
        1,
        "two failed attempts at one operation are one unfinished operation: {ops:#?}"
    );
    assert_eq!(ops[0]["issue_key"], "DC-77");
}

#[test]
fn resolve_lists_what_is_stuck() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    conflicted(&ws);

    let report = ws.json(&["resolve", "--list"]);
    let c = &report["conflicts"][0];
    assert_eq!(c["issue_key"], "PROJ-142");
    assert_eq!(c["field"], "summary");
}

#[test]
fn resolve_without_a_choice_refuses_rather_than_guessing() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    conflicted(&ws);

    let err = ws.json_err(&["resolve"], 7);
    assert_eq!(err["kind"], "missing_value");
    assert!(err["hint"].as_str().unwrap().contains("--ours"));
    assert_eq!(
        ws.json(&["status"])["conflicts"].as_array().unwrap().len(),
        1
    );
}

#[test]
fn resolve_theirs_takes_the_server_value_and_clears_the_conflict() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    conflicted(&ws);

    let report = ws.json(&["resolve", "--theirs"]);
    assert_eq!(report["strategy"], "theirs");
    assert_eq!(report["resolved"][0], "PROJ-142");
    assert!(
        report["pull"]["conflicts"].as_array().unwrap().is_empty(),
        "{report}"
    );
    assert_eq!(report["pull"]["decided"][0]["key"], "PROJ-142", "{report}");

    assert!(ws.read("PROJ-0142. Theirs.md").contains("summary: Theirs"));
    let status = ws.json(&["status"]);
    assert_eq!(status["conflicts"], json!([]));
    assert_eq!(status["dirty"], json!([]));
}

#[test]
fn resolve_ours_keeps_the_local_value_and_leaves_it_to_push() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    conflicted(&ws);

    ws.json(&["resolve", "--ours"]);

    assert!(ws.read("PROJ-0142. Ours.md").contains("summary: Ours"));
    let status = ws.json(&["status"]);
    assert_eq!(status["conflicts"], json!([]));
    assert_eq!(status["dirty"][0]["key"], "PROJ-142");
    assert!(status["dirty"][0]["fields"]
        .as_array()
        .unwrap()
        .contains(&Value::from("summary")));
}

/// The field report: after `pull --strategy merge`, `resolve --theirs` said
/// it had resolved the issue, the file kept the local values, and `resolve
/// --list` still listed both conflicts with every value null. The merge had
/// already moved base to the server's copy, so the pull `resolve` re-ran found
/// nothing to write — and only an issue it wrote had its record cleared.
#[test]
fn resolve_theirs_after_a_merging_pull_takes_the_server_side() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    merged_with_markers(&ws);

    let listed = ws.json(&["resolve", "--list"]);
    let summary = listed["conflicts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["field"] == "summary")
        .expect("summary is recorded");
    assert_eq!(summary["ours_val"], "Ours", "{listed}");
    assert_eq!(summary["theirs_val"], "Theirs", "{listed}");

    ws.json(&["resolve", "--theirs", "--yes"]);
    let text = ws.read("PROJ-0142. Theirs.md");
    assert!(text.contains("summary: Theirs"), "{text}");
    assert!(text.contains("Their steps."), "{text}");
    assert!(!text.contains("Our steps."), "{text}");
    assert!(!text.contains("<<<<<<<"), "{text}");

    assert_eq!(ws.json(&["resolve", "--list"])["conflicts"], json!([]));
    let status = ws.json(&["status"]);
    assert!(
        status["conflicts"].as_array().unwrap().is_empty(),
        "{status}"
    );
    assert!(status["dirty"].as_array().unwrap().is_empty(), "{status}");
}

#[test]
fn resolve_ours_after_a_merging_pull_keeps_the_local_side() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    merged_with_markers(&ws);

    ws.json(&["resolve", "--ours"]);
    let text = ws.read("PROJ-0142. Ours.md");
    assert!(text.contains("Our steps."), "{text}");
    assert!(!text.contains("Their steps."), "{text}");
    assert!(!text.contains("<<<<<<<"), "{text}");
    let status = ws.json(&["status"]);
    assert!(
        status["conflicts"].as_array().unwrap().is_empty(),
        "{status}"
    );
    assert_eq!(status["dirty"][0]["key"], "PROJ-142", "{status}");
}

#[test]
fn resolve_done_refuses_a_file_that_still_has_markers() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let text = ws
        .read(ISSUE_FILE)
        .replace("Steps to reproduce are below.", "Our steps.");
    ws.write(ISSUE_FILE, &text);
    ws.mutate_remote("PROJ-142", |issue| {
        let content = issue["fields"]["description"]["content"]
            .as_array_mut()
            .unwrap();
        content[2]["content"][0]["text"] = "Their steps.".into();
    });
    let out = ws
        .cmd(&["pull", "--strategy", "merge", "--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(5));
    assert!(ws.read(ISSUE_FILE).contains("<<<<<<< LOCAL"));

    let err = ws.json_err(&["resolve", "--done"], 5);
    assert_eq!(err["kind"], "conflict");
    assert!(err["hint"].as_str().unwrap().contains("<<<<<<<"));

    let cleaned: String = ws
        .read(ISSUE_FILE)
        .lines()
        .filter(|l| !l.starts_with("<<<<<<<") && !l.starts_with(">>>>>>>") && *l != "=======")
        .filter(|l| !l.contains("Their steps."))
        .collect::<Vec<_>>()
        .join("\n");
    ws.write(ISSUE_FILE, &format!("{cleaned}\n"));

    let report = ws.json(&["resolve", "--done"]);
    assert_eq!(report["strategy"], "manual");
    assert_eq!(ws.json(&["status"])["conflicts"], json!([]));
}

/// A worklog somebody logged while you worked has nothing to do with the label
/// you are sending. Dropping the issue over it is stricter than it needs to be,
/// and recovering took three commands and a full pull of the workspace.
#[test]
fn refresh_stale_retries_an_issue_whose_incoming_change_is_unrelated() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    ws.json(&["label", "add", "regular", "PROJ-142"]);

    ws.mutate_remote("PROJ-142", |issue| {
        issue["fields"]["description"] = "Someone else edited this.".into();
    });

    let refused = ws.json_code(&["push"], 5);
    assert_eq!(refused["summary"]["stale"][0], "PROJ-142");

    let out = ws.json(&["push", "--refresh-stale"]);
    assert!(
        out["summary"]["stale"].as_array().unwrap().is_empty(),
        "{out}"
    );
    assert_eq!(out["summary"]["ok"], 1, "{out}");
    assert_eq!(out["results"][0]["ops"][0]["kind"], "update_fields");
    let text = ws.read(ISSUE_FILE);
    assert!(text.contains("- regular"), "{text}");
    assert!(text.contains("Someone else edited this."), "{text}");
}

/// A change under a change is a real conflict, and stays refused.
#[test]
fn refresh_stale_leaves_a_real_conflict_alone() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    ws.json(&["set", "--field", "priority", "--value", "Low", "PROJ-142"]);

    ws.mutate_remote("PROJ-142", |issue| {
        issue["fields"]["priority"] = serde_json::json!({ "name": "Highest" });
    });

    let out = ws.json_code(&["push", "--refresh-stale"], 5);
    assert_eq!(out["summary"]["stale"][0], "PROJ-142", "{out}");
    assert!(
        out["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w.as_str().unwrap().contains("touches a field you changed")),
        "{out}"
    );
    assert!(ws.read(ISSUE_FILE).contains("priority: Low"));
}

/// A recorded conflict needs local edits to stand on. One whose file holds
/// none — given up by hand, or recorded by a version that conflicted where
/// this one merges — is cleared by the next pull instead of standing in
/// `status` for ever.
#[test]
fn a_conflict_over_a_file_with_no_local_edits_is_cleared_by_the_next_pull() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let clean = ws.read(ISSUE_FILE);
    conflicted(&ws);
    assert_eq!(
        ws.json(&["status"])["conflicts"].as_array().unwrap().len(),
        1
    );

    ws.write(ISSUE_FILE, &clean);
    ws.json(&["pull"]);
    let status = ws.json(&["status"]);
    assert!(
        status["conflicts"].as_array().unwrap().is_empty(),
        "{status}"
    );
    assert!(ws.read("PROJ-0142. Theirs.md").contains("summary: Theirs"));
}
