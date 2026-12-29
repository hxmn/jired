use crate::workspace::{
    for_each_deployment, ignore_by_hand, journaled, writes, Deployment, Ws, ISSUE_FILE,
};
use serde_json::{json, Value};

/// The account administers the fixture's project, so Jira would take a
/// `notifyUsers=false` from it.
fn administer_project(ws: &Ws) {
    std::fs::write(
        ws.fixtures.join("mypermissions.json"),
        r#"{"permissions": {"ADMINISTER_PROJECTS": {"key": "ADMINISTER_PROJECTS",
            "havePermission": true}}}"#,
    )
    .unwrap();
}

#[test]
fn status_and_diff_see_a_local_edit_without_the_network() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let text = ws.read(ISSUE_FILE).replace(
        "summary: Fix login flow",
        "summary: Fix login flow properly",
    );
    ws.write(ISSUE_FILE, &text);

    let status = ws.json(&["status"]);
    assert_eq!(status["schema"], "jired/status/1");
    let dirty = status["dirty"].as_array().unwrap();
    assert_eq!(dirty.len(), 1);
    assert_eq!(dirty[0]["key"], "PROJ-142");
    assert!(dirty[0]["fields"]
        .as_array()
        .unwrap()
        .contains(&Value::from("summary")));

    let diff = ws.json(&["diff"]);
    assert_eq!(diff["schema"], "jired/diff/1");
    assert_eq!(diff["mode"], "working-base");
    let issue = &diff["issues"][0];
    assert_eq!(issue["key"], "PROJ-142");
    let field = &issue["fields"][0];
    assert_eq!(field["field"], "summary");
    assert_eq!(field["from"], "Fix login flow");
    assert_eq!(field["to"], "Fix login flow properly");
}

#[test]
fn a_clean_workspace_reports_nothing_to_push() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let status = ws.json(&["status"]);
    assert_eq!(status["dirty"], json!([]));
    assert_eq!(status["conflicts"], json!([]));
    assert_eq!(status["pending_ops"], json!([]));

    let diff = ws.json(&["diff"]);
    assert_eq!(diff["issues"], json!([]));
}

#[test]
fn dry_run_shows_the_exact_calls_and_sends_nothing() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let text = ws
        .read(ISSUE_FILE)
        .replace("summary: Fix login flow", "summary: Renamed locally");
    ws.write(ISSUE_FILE, &text);

    let report = ws.json(&["push", "--dry-run"]);
    assert_eq!(report["schema"], "jired/push/1");
    assert_eq!(report["dry_run"], true);

    let result = &report["results"][0];
    assert_eq!(result["key"], "PROJ-142");
    let op = &result["ops"][0];
    assert_eq!(op["kind"], "update_fields");
    assert_eq!(op["status"], "planned");
    assert_eq!(op["request"]["method"], "PUT");
    assert_eq!(
        op["request"]["body"]["fields"]["summary"],
        "Renamed locally"
    );

    let status = ws.json(&["status"]);
    assert_eq!(status["dirty"].as_array().unwrap().len(), 1);
}

/// A backfill across hundreds of closed issues mailed everybody about each
/// one. `--no-notify` puts `notifyUsers=false` on every `PUT /issue` — the
/// fields and the description alike — and on nothing else, since no other
/// route takes it.
#[test]
fn no_notify_sends_issue_edits_quietly_and_shows_it_in_the_plan() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    administer_project(&ws);

    let text = ws
        .read(ISSUE_FILE)
        .replace("- backend\n", "- backend\n- sso\n")
        .replace("## Description\n", "## Description\n\nQuietly reworded.\n");
    ws.write(ISSUE_FILE, &text);
    ws.json(&["comment", "PROJ-142", "-m", "Still mails the watchers."]);

    let plan = ws.json(&["push", "--no-notify", "--dry-run"]);
    let ops = plan["results"][0]["ops"].as_array().unwrap();
    let path = |kind: &str| {
        ops.iter()
            .find(|o| o["kind"] == kind)
            .unwrap_or_else(|| panic!("no {kind} in {plan}"))["request"]["path"]
            .clone()
    };
    assert_eq!(path("update_fields"), "/issue/{key}?notifyUsers=false");
    assert_eq!(path("update_description"), "/issue/{key}?notifyUsers=false");
    assert_eq!(path("create_comment"), "/issue/{key}/comment");

    let (report, calls) = journaled(&ws, &["push", "--no-notify"]);
    assert_eq!(report["results"][0]["ok"], true, "{report}");
    let sent = writes(&calls);
    assert_eq!(
        sent.iter()
            .filter(|w| w.starts_with("PUT /issue/PROJ-142"))
            .collect::<Vec<_>>(),
        [
            "PUT /issue/PROJ-142?notifyUsers=false",
            "PUT /issue/PROJ-142?notifyUsers=false"
        ],
        "{sent:?}"
    );
    assert!(
        sent.contains(&"POST /issue/PROJ-142/comment".to_string()),
        "{sent:?}"
    );
    assert_eq!(ws.json(&["status"])["dirty"], json!([]));
}

/// An account that administers neither the project nor Jira cannot silence
/// an edit, and a server that ignored the parameter would mail everybody
/// anyway. The issue fails before its first call — the comment staged beside
/// the edit does not go either — and the error names the permission.
#[test]
fn no_notify_without_project_admin_sends_nothing_for_the_issue() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let text = ws
        .read(ISSUE_FILE)
        .replace("summary: Fix login flow", "summary: Renamed quietly");
    ws.write(ISSUE_FILE, &text);
    ws.json(&["comment", "PROJ-142", "-m", "Not sent either."]);

    let plan = ws.json_code(&["push", "--no-notify", "--dry-run"], 3);
    assert_eq!(plan["results"][0]["ok"], false, "{plan}");

    let journal = ws.path().join("calls.jsonl");
    let out = ws
        .cmd(&["push", "--no-notify", "--json"])
        .env("JIRED_FIXTURE_JOURNAL", &journal)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(3), "a missing permission is exit 3");
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    let result = &report["results"][0];
    assert_eq!(result["key"], "PROJ-142");
    assert_eq!(result["error_kind"], "auth");
    let error = result["error"].as_str().unwrap();
    assert!(error.contains("Administer Projects in PROJ"), "{error}");
    let calls: Vec<Value> = std::fs::read_to_string(&journal)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    assert!(writes(&calls).is_empty(), "{calls:?}");
    assert_eq!(ws.json(&["status"])["dirty"].as_array().unwrap().len(), 1);
}

/// `push.notify = false` is the workspace that always wants it, and a
/// command that pushes what it staged honours it as `push` does; so does
/// its own `--no-notify`.
#[test]
fn push_notify_false_and_a_staging_commands_flag_quieten_its_push() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    administer_project(&ws);

    let (_, calls) = journaled(
        &ws,
        &[
            "label",
            "add",
            "quiet-one",
            "PROJ-142",
            "--push",
            "--no-notify",
        ],
    );
    assert_eq!(
        writes(&calls),
        ["PUT /issue/PROJ-142?notifyUsers=false"],
        "{calls:?}"
    );

    ws.json(&["config", "set", "push.notify", "false"]);
    let (_, calls) = journaled(&ws, &["label", "add", "quiet-two", "PROJ-142", "--push"]);
    assert_eq!(
        writes(&calls),
        ["PUT /issue/PROJ-142?notifyUsers=false"],
        "{calls:?}"
    );

    ws.json(&["config", "set", "push.notify", "true"]);
    let (_, calls) = journaled(&ws, &["label", "add", "loud", "PROJ-142", "--push"]);
    assert_eq!(writes(&calls), ["PUT /issue/PROJ-142"], "{calls:?}");
}

#[test]
fn push_applies_a_field_edit_and_leaves_the_workspace_clean() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let text = ws
        .read(ISSUE_FILE)
        .replace("- backend\n", "- backend\n- sso\n");
    ws.write(ISSUE_FILE, &text);

    let report = ws.json(&["push"]);
    let result = &report["results"][0];
    assert_eq!(result["ok"], true);
    assert_eq!(result["ops"][0]["kind"], "update_fields");
    assert_eq!(result["ops"][0]["status"], "done");

    let status = ws.json(&["status"]);
    assert!(
        status["dirty"].as_array().unwrap().is_empty(),
        "base must advance after a confirmed push: {status}"
    );
    assert!(ws.read(ISSUE_FILE).contains("- sso"));
}

#[test]
fn push_creates_a_new_comment_and_rewrites_its_heading_with_the_real_id() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let text = ws.read(ISSUE_FILE).replace(
        "## Worklogs",
        "### [new]\n\nFixed by rotating the IdP cert.\n\n## Worklogs",
    );
    ws.write(ISSUE_FILE, &text);

    let report = ws.json(&["push"]);
    let ops = report["results"][0]["ops"].as_array().unwrap();
    assert!(ops
        .iter()
        .any(|o| o["kind"] == "create_comment" && o["status"] == "done"));

    let after = ws.read(ISSUE_FILE);
    assert!(
        !after.contains("### [new]"),
        "the placeholder must be replaced"
    );
    assert!(after.contains("Fixed by rotating the IdP cert."));
    assert!(
        after.contains("### [c-9"),
        "the comment must come back with a server id:\n{after}"
    );
}

/// `--verify` compares what the description says, not how the file spells
/// it: the read-back is the renderer's spelling, and a description the
/// server held exactly as asked failed with exit 10 over `~x~` against
/// `~~x~~`.
#[test]
fn verify_accepts_a_description_spelled_differently_from_the_read_back() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["pull"]);
    let file = ws.issue_file();
    let text = ws.read(file).replace(
        "for the rollback plan.",
        "for the rollback plan.\n\nA ~struck~ and _leaning_ word,\nwrapped onto a second line.",
    );
    ws.write(file, &text);

    let report = ws.json(&["push", "DC-77", "--verify"]);
    assert_eq!(
        report["verify"].as_array().map(Vec::len),
        Some(0),
        "{report}"
    );
}

/// A rewritten description is a change `diff --stat` has to name: "0
/// field(s), +3 -1" read as nothing to send.
#[test]
fn diff_stat_names_what_changed() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["pull"]);
    let file = ws.issue_file();
    let text = ws.read(file).replace(
        "for the rollback plan.",
        "for the rollback plan.\n\nA new paragraph.",
    );
    ws.write(file, &text);

    let out = ws.cmd(&["diff", "--stat"]).output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("DC-77"), "{stdout}");
    assert!(stdout.contains("Description, +"), "{stdout}");
    assert!(
        stdout.contains("1 issue(s), 0 field(s) and 1 section(s) changed"),
        "{stdout}"
    );
    assert_eq!(ws.json(&["diff"])["stat"]["sections"], 1);
}

/// A task item with a list under it has nowhere to go in a task list, and
/// the nested item went missing on push; now the push says so first.
#[test]
fn a_task_item_with_a_list_under_it_is_not_sent_short() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let edited = ws.read(ISSUE_FILE).replace(
        "Steps to reproduce are below.",
        "Steps to reproduce are below.\n\n- [ ] log in\n  - with SSO on",
    );
    ws.write(ISSUE_FILE, &edited);
    let report = ws.json_code(&["push"], 6);
    assert!(
        report["results"][0]["error"]
            .as_str()
            .unwrap()
            .contains("task item"),
        "{report}"
    );
    let report = ws.json(&["push", "--allow-lossy", "--dry-run"]);
    assert_eq!(report["results"][0]["ok"], true, "{report}");
}

#[test]
fn a_field_edit_pushes_on_both_deployments() {
    for_each_deployment(|ws| {
        let file = ws.issue_file();
        let text = ws
            .read(file)
            .replace("- security\n", "- security\n- audited\n");
        let text = text.replace("- auth\n", "- auth\n- audited\n");
        ws.write(file, &text);

        let report = ws.json(&["push"]);
        let result = &report["results"][0];
        assert_eq!(result["ok"], true, "{:?}: {report}", ws.deployment);
        assert_eq!(result["ops"][0]["kind"], "update_fields");

        let status = ws.json(&["status"]);
        assert!(
            status["dirty"].as_array().unwrap().is_empty(),
            "{:?} left the workspace dirty: {status}",
            ws.deployment
        );
    });
}

/// Jira's field configuration is per project, per issue type and per screen, so
/// an issue can have a priority while the screen you edit it through offers no
/// way to set one. That `PUT` is a 400 naming a screen, arriving after the push
/// has sent everything else. Asked first, it is a refusal at plan time that
/// names the field.
#[test]
fn a_field_the_edit_screen_lacks_is_refused_before_the_server_sees_it() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.write_fixture(
        "editmeta-DC-77.json",
        &serde_json::json!({"fields": {
            "summary": {"name": "Summary", "required": true, "operations": ["set"]},
            "description": {"name": "Description", "required": false, "operations": ["set"]},
            "labels": {"name": "Labels", "required": false, "operations": ["add", "remove", "set"]},
        }}),
    );
    ws.init();
    ws.json(&["pull"]);

    let file = Deployment::DataCenter.issue_file();
    let text = ws.read(file);
    ws.write(file, &text.replace("priority: High", "priority: Low"));

    let dry = ws.json_code(&["push", "--dry-run"], 2);
    let result = &dry["results"][0];
    assert_eq!(result["ok"], false, "{dry}");
    let shown = serde_json::to_string(result).unwrap();
    // This fixture's `/field` lists no system fields, so the id is the name (ADR-0047).
    assert!(
        shown.contains("priority is not on the edit screen"),
        "the refusal has to name the field: {shown}"
    );
    assert_eq!(result["error_kind"], "usage", "{dry}");

    let journal = ws.path().join("calls.jsonl");
    ws.cmd(&["push", "--json"])
        .env("JIRED_FIXTURE_JOURNAL", &journal)
        .output()
        .unwrap();
    let sent = std::fs::read_to_string(&journal).unwrap_or_default();
    assert!(
        !sent.contains("\"PUT\""),
        "no field update should have gone out:\n{sent}"
    );
    assert!(ws.read(file).contains("priority: Low"));
}

/// `key:` and `id:` identify the issue; an edit to either is a hard error
/// (architecture.md). It was read as nothing — `status` said nothing to push —
/// and `doctor` renamed the file after the new key and repointed the issue's
/// row at it (live run F-029).
#[test]
fn an_edited_key_is_refused_and_doctor_does_not_follow_it() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let text = ws
        .read(ISSUE_FILE)
        .replace("key: PROJ-142", "key: PROJ-99998");
    ws.write(ISSUE_FILE, &text);

    let status = ws.json(&["status"]);
    let warnings = status["warnings"].as_array().unwrap();
    // A rendered copy of the warning once came back as a second entry (ADR-0046).
    assert_eq!(warnings.len(), 1, "{status}");
    assert!(
        warnings[0]["message"].to_string().contains("PROJ-99998"),
        "{status}"
    );

    let push = ws.json_code(&["push", "--dry-run"], 2);
    assert_eq!(push["results"][0]["ok"], false, "{push}");
    assert!(
        push["results"][0]["error"].to_string().contains("`key:`"),
        "{push}"
    );

    let out = ws.cmd(&["doctor", "--json"]).output().unwrap();
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    let names = report["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "filenames")
        .cloned()
        .expect("a filenames check");
    assert_ne!(names["status"], "fixed", "{report}");
    assert!(ws.path().join(ISSUE_FILE).is_file(), "doctor renamed it");
}

/// The description travels in the same `PUT` as the fields, so it is asked
/// about on the same screen.
#[test]
fn a_description_edit_is_checked_against_the_edit_screen() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.write_fixture(
        "editmeta-DC-77.json",
        &serde_json::json!({"fields": {
            "summary": {"name": "Summary", "required": true, "operations": ["set"]},
        }}),
    );
    ws.init();
    ws.json(&["pull"]);

    let file = Deployment::DataCenter.issue_file();
    let text = ws.read(file);
    ws.write(
        file,
        &text.replace(
            Deployment::DataCenter.editable_line(),
            "Rolled back on the standby node instead.",
        ),
    );

    let dry = ws.json_code(&["push", "--dry-run"], 2);
    let shown = serde_json::to_string(&dry["results"][0]).unwrap();
    assert!(shown.contains("escription"), "{shown}");
}

/// `summary.failed: 0` is true of what a push attempted, and silent about the
/// queue: an operation an *earlier* push left unfinished sat invisible in the
/// report a caller actually reads, and finding it took `jired status`. It is a
/// warning now — for issues this push did not touch, since an issue in
/// `results` already tells its own story.
#[test]
fn push_warns_about_unfinished_work_it_did_not_touch() {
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

    let report = ws.json(&["push", "DC-78", "--dry-run"]);
    assert!(report["results"].as_array().unwrap().is_empty(), "{report}");
    let warning = report["warnings"][0].as_str().unwrap_or_default();
    assert!(warning.contains("DC-77"), "{report}");
    assert!(warning.contains("assign"), "{report}");
    assert!(warning.contains("--resume"), "{report}");

    let report = ws.json_code(&["push"], 10);
    assert!(
        report["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .all(|w| !w.as_str().unwrap_or_default().contains("DC-77")),
        "{report}"
    );
}

/// A field jired cannot send must not be reported as a clean success. `epic`
/// is in the format and in `diff`, and on Data Center — where it is the Epic
/// Link field — push has no call for it; saying so is the difference between
/// a known gap and a lost value.
#[test]
fn a_field_push_cannot_send_is_warned_about_rather_than_dropped() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["pull"]);

    let file = Deployment::DataCenter.issue_file();
    let text = ws.read(file).replace("epic: DC-50", "epic: DC-100");
    ws.write(file, &text);

    let diff = ws.json(&["diff"]);
    assert!(
        diff["issues"][0]["fields"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["field"] == "epic"),
        "{diff}"
    );

    let push = ws.json(&["push"]);
    let warnings = push["warnings"].as_array().unwrap();
    assert!(
        warnings
            .iter()
            .any(|w| w.as_str().unwrap().contains("`epic`")),
        "no warning about the field that was not sent: {push}"
    );
}

/// A write the server accepts and does not apply passes a plain push; under
/// `--verify` the field is named with what was asked and what is there, and
/// the push exits 10.
#[test]
fn verify_names_a_field_the_server_did_not_take() {
    let ws = Ws::new();
    ws.write_fixture("ignored.json", &serde_json::json!(["PUT /issue/PROJ-142"]));
    ws.init();
    ws.json(&["pull"]);
    ws.json(&["label", "add", "verified-label", "PROJ-142"]);

    let report = ws.json_code(&["push", "--verify"], 10);
    let found = report["verify"].as_array().unwrap();
    let labels = found
        .iter()
        .find(|m| m["field"] == "labels")
        .unwrap_or_else(|| panic!("labels not reported: {report}"));
    assert_eq!(labels["key"], "PROJ-142");
    assert!(
        labels["expected"].to_string().contains("verified-label"),
        "{report}"
    );
    assert!(
        !labels["actual"].to_string().contains("verified-label"),
        "{report}"
    );
}

/// The field report: `link … --push --dry-run` wrote the link into the file
/// and left it staged, so the next plain `push` would have sent it; and
/// `--dry-run` without `--push` was refused. Every staging command now puts the
/// file back after a dry run — what it held before, not base, so edits already
/// waiting there survive — and `--dry-run` alone is the dry run of the push.
#[test]
fn a_dry_run_of_a_staging_command_leaves_the_files_as_they_were() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let waiting = ws
        .read(ISSUE_FILE)
        .replace("summary: Fix login flow", "summary: Fix the login flow");
    ws.write(ISSUE_FILE, &waiting);
    let renamed = "PROJ-0142. Fix the login flow.md";
    std::fs::rename(ws.path().join(ISSUE_FILE), ws.path().join(renamed)).unwrap();
    let before = ws.read(renamed);

    for args in [
        &[
            "link",
            "PROJ-142",
            "is blocked by",
            "PROJ-143",
            "--push",
            "--dry-run",
        ][..],
        &["link", "PROJ-142", "is blocked by", "PROJ-143", "--dry-run"],
        &["label", "add", "release", "PROJ-142", "--dry-run"],
        &["sprint", "add", "PROJ-142", "--sprint", "43", "--dry-run"],
        &[
            "set",
            "--field",
            "summary",
            "--value",
            "Renamed",
            "PROJ-142",
            "--dry-run",
        ],
        &["comment", "PROJ-142", "-m", "a note", "--dry-run"],
        &["logwork", "PROJ-142", "1h", "--dry-run"],
    ] {
        let out = ws.json(args);
        assert_eq!(out["push"]["dry_run"], true, "{args:?}: {out}");
        assert_ne!(out["staged"], true, "{args:?}: {out}");
        assert_eq!(ws.read(renamed), before, "{args:?} left the file changed");
    }
    let status = ws.json(&["status"]);
    let dirty = status["dirty"].as_array().unwrap();
    assert_eq!(
        dirty.len(),
        1,
        "only the edit that was already there: {status}"
    );
}

/// A 2xx is not evidence. The reported case in one push: a `parent` and a sprint
/// the server accepted, applied neither of, and reported `"status": "done"` for
/// — after which the file was rewritten from the server and both edits were
/// gone, under exit 0.
#[test]
fn a_change_the_server_accepts_and_ignores_fails_the_push() {
    let ws = Ws::new();
    ws.write_fixture(
        "ignored.json",
        &serde_json::json!([
            "PUT /issue/PROJ-142",
            "POST /rest/agile/1.0/sprint/43/issue",
        ]),
    );
    ws.init();
    ws.json(&["pull"]);

    let text = ws
        .read(ISSUE_FILE)
        .replace("sprint: Sprint 42", "sprint: Sprint 43")
        .replace("type: Story", "type: Story\nparent: PROJ-150");
    ws.write(ISSUE_FILE, &text);

    let report = ws.json_code(&["push", "--yes"], 10);
    assert_eq!(report["summary"]["ok"], 0, "{report}");
    assert_eq!(report["summary"]["failed"], 1, "{report}");

    let result = &report["results"][0];
    assert_eq!(result["ok"], false, "{report}");
    for op in result["ops"].as_array().unwrap() {
        assert_eq!(op["status"], "failed", "{report}");
        assert!(op["error"].is_string(), "{report}");
        assert!(op["request"]["path"].is_string(), "{report}");
    }
    let errors = result["ops"].to_string();
    assert!(errors.contains("the parent is still unset"), "{errors}");
    assert!(errors.contains("still in Sprint 42"), "{errors}");

    let after = ws.read(ISSUE_FILE);
    assert!(after.contains("sprint: Sprint 43"), "{after}");
    assert!(after.contains("parent: PROJ-150"), "{after}");
    assert_eq!(ws.json(&["status"])["dirty"][0]["key"], "PROJ-142");
}

/// Checking whether a push went through should not mean walking every
/// operation of every issue.
#[test]
fn push_leads_with_a_one_line_summary() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    ws.json(&["label", "add", "regular", "PROJ-142", "PROJ-150"]);

    let push = ws.json(&["push"]);
    assert_eq!(push["summary"]["ok"], 2);
    assert_eq!(push["summary"]["failed"], 0);
    assert_eq!(push["summary"]["stale"], json!([]));
}

/// `diff`, `status` and `push` answer one question about one working copy, and
/// they have to answer it alike. A file whose bytes are exactly what the last
/// pull wrote holds no edit — but base re-rendered under today's rules can
/// differ from it anyway: a field the renderer has learned since the file was
/// written, or `ignored_custom_fields` changed underneath it. `diff` used to
/// report that drift as a sendable change while `status` said clean and `push`
/// sent nothing, and telling which of the three was lying took a dry run.
#[test]
fn an_untouched_file_diffs_clean_however_base_renders_today() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["pull"]);

    // By hand, so the file keeps a field that base no longer renders (ADR-0046).
    ignore_by_hand(&ws, "customfield_10300");

    let status = ws.json(&["status"]);
    assert!(status["dirty"].as_array().unwrap().is_empty(), "{status}");
    let diff = ws.json(&["diff"]);
    assert_eq!(
        diff["issues"].as_array().map(Vec::len),
        Some(0),
        "diff must not report a change no push will send: {diff}"
    );
    let dry = ws.json(&["push", "--dry-run"]);
    assert!(dry["results"].as_array().unwrap().is_empty(), "{dry}");

    let file = Deployment::DataCenter.issue_file();
    let text = ws.read(file).replace("priority: High", "priority: Low");
    ws.write(file, &text);
    let diff = ws.json(&["diff"]);
    assert!(
        diff["issues"][0]["fields"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["field"] == "priority"),
        "{diff}"
    );
}

/// zsh does not word-split `$keys`, so `jired push $keys` hands over one
/// argument holding every key. That read as a file name — a key and a summary
/// — and pushed the first issue alone, reporting success.
#[test]
fn several_keys_in_one_argument_are_refused_rather_than_cut_to_the_first() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    ws.write(
        ISSUE_FILE,
        &ws.read(ISSUE_FILE)
            .replace("Fix login flow", "Fix the login flow"),
    );

    let err = ws.json_err(&["push", "PROJ-142 PROJ-150 PROJ-143"], 2);
    assert_eq!(
        err["details"]["keys"],
        serde_json::json!(["PROJ-142", "PROJ-150", "PROJ-143"])
    );
    ws.json_err(&["diff", "PROJ-142 PROJ-150"], 2);

    let ok = ws.json(&["push", "--dry-run", ISSUE_FILE]);
    assert_eq!(ok["results"][0]["key"], "PROJ-142");
}

/// A key the workspace does not have is a failure, not an empty push: "nothing
/// to push" read as the issue being clean.
#[test]
fn a_named_issue_the_workspace_does_not_have_fails_the_push() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    ws.write(
        ISSUE_FILE,
        &ws.read(ISSUE_FILE)
            .replace("Fix login flow", "Fix the login flow"),
    );

    let out = ws.json_code(&["push", "--dry-run", "PROJ-142", "PROJ-9999"], 2);
    let by_key = |key: &str| {
        out["results"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["key"] == key)
            .unwrap_or_else(|| panic!("{out}"))
            .clone()
    };
    assert_eq!(by_key("PROJ-142")["ok"], true);
    let missing = by_key("PROJ-9999");
    assert_eq!(missing["ok"], false);
    assert!(missing["error"]
        .as_str()
        .unwrap()
        .contains("not in this workspace"));

    let out = ws.json_code(&["push", "--dry-run", "PROJ-9999"], 2);
    assert_eq!(out["results"].as_array().unwrap().len(), 1, "{out}");
}

/// Staging a frontmatter field must leave the body alone. A description whose
/// own headings are `h2.` renders them as `## `, which the file reader took for
/// sections of the file: the description ended at the first one, the rest was
/// moved below `## Attachments` on the rewrite, and the push planned an
/// `update_description` that would have emptied it in Jira. A comment with a
/// heading of its own was the same, and an `h3.` in one stopped the file
/// parsing at all. And a code block with CRLF endings lost its `\r` when the
/// file was read back, so the untouched comment was planned as an edit.
#[test]
fn staging_a_field_leaves_headings_and_line_endings_in_rich_text_alone() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.mutate_remote("DC-77", |issue| {
        issue["fields"]["description"] = Value::from(
            "h2. Задача\n\nRotate the bind account.\n\nh2. Критерии\n\n* the new secret works\n\nh1. Notes\n\nnone",
        );
        issue["fields"]["comment"]["comments"][0]["body"] = Value::from(
            "Done.\n\nh2. Log\n\n{code}\r\nbind: ok\r\nsearch: ok\r\n{code}\n\nh3. Next\n\nnothing",
        );
    });
    ws.init();
    ws.json(&["pull"]);
    let file = ws.issue_file();
    let before = ws.read(file);
    let body_of = |text: &str| text.split_once("\n---\n").unwrap().1.to_string();

    ws.json(&[
        "set",
        "--field",
        "fix_versions",
        "--value",
        "2026.09",
        "DC-77",
    ]);
    let after = ws.read(file);
    assert_eq!(
        body_of(&before),
        body_of(&after),
        "only the frontmatter may change"
    );

    let diff = ws.json(&["diff", "DC-77"]);
    let fields: Vec<&str> = diff["issues"][0]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["field"].as_str().unwrap())
        .collect();
    assert_eq!(fields, ["fix_versions"], "{diff}");

    let dry = ws.json(&["push", "--dry-run"]);
    let kinds: Vec<&str> = dry["results"][0]["ops"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["update_fields"], "{dry}");
}

/// A file an earlier jired already rewrote has its description's headings below
/// `## Attachments` and the description cut short. The reader is fixed, but the
/// file still says so: pushing it is refused at plan time, and `reset` is the
/// way back.
#[test]
fn a_description_an_earlier_rewrite_cut_short_is_not_pushed() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.mutate_remote("DC-77", |issue| {
        issue["fields"]["description"] =
            Value::from("h2. Задача\n\nRotate the bind account.\n\nh2. Критерии\n\n* it works");
    });
    ws.init();
    ws.json(&["pull"]);
    let file = ws.issue_file();
    let clean = ws.read(file);

    let (head, rest) = clean.split_once("## Description\n\n").unwrap();
    let (description, rest) = rest.split_once("## Checklist").unwrap();
    let damaged = format!("{head}## Description\n\n## Checklist{rest}\n{description}")
        .replace("fix_versions:\n- 2026.08", "fix_versions:\n- 2026.09");
    ws.write(file, &damaged);

    let dry = ws.json_code(&["push", "--dry-run"], 2);
    let result = &dry["results"][0];
    assert!(
        result["error"]
            .as_str()
            .unwrap()
            .contains("`## Задача` belongs inside"),
        "{dry}"
    );
    assert!(result["hint"]
        .as_str()
        .unwrap()
        .contains("jired reset DC-77"));

    ws.json(&["reset", "DC-77", "--yes"]);
    assert_eq!(ws.read(file), clean);
}
