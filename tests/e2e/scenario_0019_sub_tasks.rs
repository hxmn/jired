use crate::workspace::{for_each_deployment, now_rfc3339, Deployment, Ws, ISSUE_FILE};
use serde_json::{json, Value};

const DC_SUB_TASK: &str = "DC-0079. Update the connector config.md";

/// A line added under `## Children` without a key asks for a sub-task, and
/// push has no call that makes one: it sent nothing, said nothing, and the
/// rewritten file no longer had the line (live run F-019). Refused, the text
/// stays.
#[test]
fn a_new_line_under_children_is_refused_and_kept() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let text = ws
        .read(ISSUE_FILE)
        .replace("## Children\n\n", "## Children\n\n- [ ] brand new child\n");
    assert!(text.contains("brand new child"), "{text}");
    ws.write(ISSUE_FILE, &text);

    let push = ws.json_code(&["push"], 2);
    assert_eq!(push["results"][0]["ok"], false, "{push}");
    assert!(push.to_string().contains("brand new child"), "{push}");
    assert!(ws.read(ISSUE_FILE).contains("- [ ] brand new child"));
}

/// A sub-task is not a board item: it takes its sprint from its parent, and the
/// board call for one is accepted and ignored. Reported as a `push` that failed
/// with the edit still in the file, because the alternative — what actually
/// happened — was `"status": "done"`, exit 0, and the line quietly rewritten
/// back to the parent's sprint on the way out.
#[test]
fn a_sub_task_cannot_be_moved_into_a_sprint_of_its_own() {
    const SUB_TASK: &str = "PROJ-0143. Add integration test.md";
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let text = ws.read(SUB_TASK);
    assert!(!text.contains("sprint:"), "{text}");
    ws.write(
        SUB_TASK,
        &text.replace("type: Sub-task", "type: Sub-task\nsprint: Sprint 43"),
    );

    for args in [&["push", "--dry-run"][..], &["push", "--yes"][..]] {
        let report = ws.json_code(args, 2);
        let result = &report["results"][0];
        assert_eq!(result["key"], "PROJ-143", "{report}");
        assert_eq!(result["ok"], false, "{report}");
        assert!(
            result["error"].as_str().unwrap().contains("its parent"),
            "{report}"
        );
        assert!(
            result["hint"].as_str().unwrap().contains("PROJ-142"),
            "the hint names the issue to move instead: {report}"
        );
        assert!(result["ops"].as_array().unwrap().is_empty(), "{report}");
    }

    assert!(ws.read(SUB_TASK).contains("sprint: Sprint 43"));
    assert_eq!(ws.json(&["status"])["dirty"][0]["key"], "PROJ-143");
}

/// Data Center re-parents a sub-task through the Move wizard, which is a web
/// action rather than a REST endpoint — `PUT /issue` takes `parent`, answers
/// success and leaves it where it was. The plan has to say which of the two it
/// is sending, and the push has to send it.
///
/// Basic auth throughout: the wizard is a Jira *page*, and only a credential
/// Seraph authenticates pages with reaches one.
#[test]
fn a_sub_task_moves_to_another_parent_on_data_center() {
    let ws = Ws::of(Deployment::DataCenter).with_auth("basic");
    ws.init();
    ws.json(&["pull"]);

    let text = ws.read(DC_SUB_TASK);
    assert!(text.contains("parent: DC-77"), "{text}");
    ws.write(DC_SUB_TASK, &text.replace("parent: DC-77", "parent: DC-78"));

    let planned = ws.json(&["push", "--dry-run"]);
    let op = &planned["results"][0]["ops"][0];
    assert_eq!(op["kind"], "move_parent", "{planned}");
    assert_eq!(op["summary"], "DC-77 → DC-78", "{planned}");
    assert_eq!(
        op["request"]["path"], "/secure/MoveSubTaskParent.jspa",
        "{planned}"
    );

    let journal = ws.path().join("calls.jsonl");
    let out = ws
        .cmd(&["push", "--yes"])
        .arg("--json")
        .env("JIRED_FIXTURE_JOURNAL", &journal)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let calls: Vec<Value> = std::fs::read_to_string(&journal)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert!(
        calls
            .iter()
            .any(|c| c["path"] == "/secure/MoveSubTaskParent.jspa"
                && c["body"]["parentIssue"] == "DC-78"),
        "the wizard was driven: {calls:?}"
    );
    assert!(
        !calls
            .iter()
            .any(|c| c["body"]["fields"]["parent"].is_object()),
        "no PUT carried the parent: {calls:?}"
    );

    assert!(ws.read(DC_SUB_TASK).contains("parent: DC-78"));
    assert_eq!(ws.json(&["status"])["dirty"], json!([]));
}

/// Jira does not touch a parent when a sub-task is created under it, so the
/// parent is never part of the next incremental fetch, and `## Children` stayed
/// empty however many pulls followed. The push knows where each new sub-task
/// went, and the parent's file says so before the command returns.
#[test]
fn a_pushed_sub_task_is_listed_under_its_parent_at_once() {
    for_each_deployment(|ws| {
        let parent = ws.issue_file();
        let before = ws.read(parent);
        ws.json(&[
            "create",
            "--type",
            "Sub-task",
            "--parent",
            ws.deployment.key(),
            "-s",
            "Write the migration note",
        ]);
        let push = ws.json(&["push"]);
        let new_key = push["results"][0]["new_key"].as_str().expect("created");

        let after = ws.read(parent);
        assert!(
            after.contains(&format!("- [ ] {new_key} Write the migration note")),
            "{:?}: {after}",
            ws.deployment
        );
        let listed = |text: &str| -> Vec<String> {
            text.split("## Children")
                .nth(1)
                .and_then(|rest| rest.split("\n## ").next())
                .unwrap_or_default()
                .lines()
                .filter(|l| l.starts_with("- ["))
                .map(str::to_string)
                .collect()
        };
        assert_eq!(listed(&after)[..listed(&before).len()], listed(&before)[..]);

        let status = ws.json(&["status"]);
        assert!(status["dirty"].as_array().unwrap().is_empty(), "{status}");
        assert!(status["behind"].as_array().unwrap().is_empty(), "{status}");
        let pulled = ws.json(&["pull"]);
        assert!(pulled["updated"].as_array().unwrap().is_empty(), "{pulled}");
        assert_eq!(ws.read(parent), after);
    });
}

/// A parent with unpushed edits of its own is merged into, not overwritten,
/// when a sub-task pushed on its own lands under it.
#[test]
fn a_pushed_sub_task_merges_into_a_parent_with_local_edits() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let text = ws
        .read(ISSUE_FILE)
        .replace("- backend\n", "- backend\n- local-only\n");
    ws.write(ISSUE_FILE, &text);
    let created = ws.json(&[
        "create",
        "--type",
        "Sub-task",
        "--parent",
        "PROJ-142",
        "-s",
        "Write the migration note",
    ]);
    let temp_key = created["key"].as_str().unwrap();
    let push = ws.json(&["push", temp_key]);
    let new_key = push["results"][0]["new_key"].as_str().expect("created");

    let after = ws.read(ISSUE_FILE);
    assert!(after.contains("- local-only"), "the local edit survived");
    assert!(after.contains(&format!("{new_key} Write the migration note")));
    assert_eq!(ws.json(&["status"])["dirty"][0]["key"], "PROJ-142");
}

/// The same staleness from the other side: a sub-task created or moved in the
/// web UI arrives in the next fetch on its own, and its parent — old and new —
/// has to follow it in that one pull.
#[test]
fn a_sub_task_created_or_moved_on_the_server_reaches_its_parent_in_one_pull() {
    const DC_ROLLBACK: &str = "DC-0078. Document the LDAP rollback plan.md";
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["pull"]);

    let path = ws.fixtures.join("issues.json");
    let mut issues: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let mut created = issues
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["key"] == "DC-79")
        .unwrap()
        .clone();
    created["id"] = "20504".into();
    created["key"] = "DC-80".into();
    created["fields"]["summary"] = "Rehearse the rollback".into();
    created["fields"]["parent"] = serde_json::json!({"key": "DC-78"});
    created["fields"]["updated"] = now_rfc3339().into();
    issues.as_array_mut().unwrap().push(created);
    std::fs::write(&path, serde_json::to_string_pretty(&issues).unwrap()).unwrap();

    let report = ws.json(&["pull"]);
    let updated: Vec<&str> = report["updated"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["key"].as_str().unwrap())
        .collect();
    assert_eq!(updated, ["DC-78"], "{report}");
    assert!(ws
        .read(DC_ROLLBACK)
        .contains("- [ ] DC-80 Rehearse the rollback"));

    ws.mutate_remote("DC-79", |issue| {
        issue["fields"]["parent"] = serde_json::json!({"key": "DC-78"});
    });
    ws.json(&["pull"]);
    let rollback = ws.read(DC_ROLLBACK);
    assert!(
        rollback.contains("- [ ] DC-79 Update the connector config")
            && rollback.contains("- [ ] DC-80 Rehearse the rollback"),
        "{rollback}"
    );
    assert!(
        !ws.read(Deployment::DataCenter.issue_file())
            .contains("DC-79 "),
        "and gone from the old parent"
    );

    let status = ws.json(&["status"]);
    assert!(status["dirty"].as_array().unwrap().is_empty(), "{status}");
    assert!(status["behind"].as_array().unwrap().is_empty(), "{status}");
}

/// The wizard answers in HTML, so a step that renders is not a move that
/// happened. The push re-reads the issue, and a parent that did not move fails
/// the operation with the edit still in the file — the same protection the
/// swallowed field update gets.
#[test]
fn a_re_parenting_the_server_does_not_make_fails_the_push() {
    let ws = Ws::of(Deployment::DataCenter).with_auth("basic");
    ws.write_fixture(
        "ignored.json",
        &serde_json::json!(["POST /secure/MoveSubTaskParent.jspa"]),
    );
    ws.init();
    ws.json(&["pull"]);

    let text = ws.read(DC_SUB_TASK);
    ws.write(DC_SUB_TASK, &text.replace("parent: DC-77", "parent: DC-78"));

    let report = ws.json_code(&["push", "--yes"], 10);
    let result = &report["results"][0];
    assert_eq!(result["ok"], false, "{report}");
    assert!(
        result["error"]
            .as_str()
            .unwrap()
            .contains("the parent is still DC-77"),
        "{report}"
    );

    assert!(ws.read(DC_SUB_TASK).contains("parent: DC-78"));
    assert_eq!(ws.json(&["status"])["dirty"][0]["key"], "DC-79");
}

/// The two moves Jira has no wizard page for. Refused while the edit is on
/// screen, rather than sent and answered with a page nobody can read.
#[test]
fn a_sub_task_cannot_lose_its_parent_or_change_project() {
    let ws = Ws::of(Deployment::DataCenter).with_auth("basic");
    ws.init();
    ws.json(&["pull"]);
    let original = ws.read(DC_SUB_TASK);

    ws.write(DC_SUB_TASK, &original.replace("parent: DC-77\n", ""));
    let report = ws.json_code(&["push", "--dry-run"], 2);
    assert!(
        report["results"][0]["error"]
            .as_str()
            .unwrap()
            .contains("without a parent"),
        "{report}"
    );

    ws.write(
        DC_SUB_TASK,
        &original.replace("parent: DC-77", "parent: OPS-12"),
    );
    let report = ws.json_code(&["push", "--dry-run"], 2);
    assert!(
        report["results"][0]["error"]
            .as_str()
            .unwrap()
            .contains("another project"),
        "{report}"
    );

    assert!(ws.read(DC_SUB_TASK).contains("parent: OPS-12"));
}

/// `jired parent` is the same edit without opening the file, and stages like
/// every other write command.
#[test]
fn parent_stages_a_move_and_pushes_it() {
    let ws = Ws::of(Deployment::DataCenter).with_auth("basic");
    ws.init();
    ws.json(&["pull"]);

    let staged = ws.json(&["parent", "DC-79", "--to", "DC-78"]);
    assert_eq!(staged["schema"], "jired/parent/1", "{staged}");
    assert_eq!(staged["parent"], "DC-78", "{staged}");
    assert_eq!(staged["issues"][0]["key"], "DC-79", "{staged}");
    assert_eq!(staged["issues"][0]["changed"], true, "{staged}");
    assert_eq!(staged["pushed"], false, "{staged}");
    assert!(ws.read(DC_SUB_TASK).contains("parent: DC-78"));
    assert_eq!(ws.json(&["status"])["dirty"][0]["key"], "DC-79");

    let again = ws.json(&["parent", "DC-79", "--to", "DC-78"]);
    assert_eq!(again["issues"][0]["changed"], false, "{again}");
    ws.json(&["push", "--yes"]);

    let pushed = ws.json(&["parent", "DC-79", "--to", "DC-77", "--push"]);
    assert_eq!(pushed["push"]["summary"]["ok"], 1, "{pushed}");
    assert_eq!(
        pushed["push"]["results"][0]["ops"][0]["kind"], "move_parent",
        "{pushed}"
    );
    assert!(ws.read(DC_SUB_TASK).contains("parent: DC-77"));
}

/// An issue cannot hang off itself, and a mistyped `--to` is what that usually
/// is. Caught before the file is written rather than by the server.
#[test]
fn parent_refuses_an_issue_as_its_own_parent() {
    let ws = Ws::of(Deployment::DataCenter).with_auth("basic");
    ws.init();
    ws.json(&["pull"]);

    let out = ws
        .cmd(&["parent", "DC-79", "--to", "DC-79"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(ws.read(DC_SUB_TASK).contains("parent: DC-77"));
}

/// The Move wizard is a Jira page, and a personal access token authenticates
/// the REST API and nothing else: the request is bounced to the session-timeout
/// page, which Jira serves as HTTP 200. 0.4.0 planned the move anyway and found
/// out afterwards. The credential is known before anything is sent, so the
/// refusal belongs in the plan — `--dry-run` has to show it, which is what
/// makes a green plan worth trusting.
#[test]
fn a_move_needing_a_web_page_is_refused_under_a_token_that_cannot_open_one() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["pull"]);

    let text = ws.read(DC_SUB_TASK);
    ws.write(DC_SUB_TASK, &text.replace("parent: DC-77", "parent: DC-78"));

    for args in [&["push", "--dry-run"][..], &["push", "--yes"][..]] {
        let report = ws.json_code(args, 2);
        let result = &report["results"][0];
        assert_eq!(result["ok"], false, "{report}");
        assert!(
            result["error"].as_str().unwrap().contains("web page"),
            "{report}"
        );
        assert!(
            result["hint"].as_str().unwrap().contains("--auth basic"),
            "the way out is named: {report}"
        );
        assert!(result["ops"].as_array().unwrap().is_empty(), "{report}");
    }

    assert!(ws.read(DC_SUB_TASK).contains("parent: DC-78"));
    assert_eq!(ws.json(&["status"])["dirty"][0]["key"], "DC-79");
}

/// And `jired parent` says it while staging, rather than letting the push be
/// where it comes out. A warning, not a refusal: the line is what the file
/// should say once the sub-task is moved in Jira.
#[test]
fn parent_warns_when_the_credential_cannot_reach_the_wizard() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["pull"]);

    let out = ws
        .cmd(&["parent", "DC-79", "--to", "DC-78"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("DC-79"), "{stderr}");
    assert!(stderr.contains("web page"), "{stderr}");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("--auth basic"), "{stdout}");
    assert!(ws.read(DC_SUB_TASK).contains("parent: DC-78"));

    // This parent is an ordinary field update, so a warning would be noise (ADR-0047).
    let out = ws
        .cmd(&["parent", "DC-78", "--to", "DC-77"])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(
        !String::from_utf8_lossy(&out.stderr).contains("web page"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A subtask whose summary ends in a space used to put `diff` and `status`
/// permanently at odds: `## Children` is line-based, so reading the file back
/// trimmed the title the snapshot still held, and every issue with such a child
/// was reported as modified while `status` called the workspace clean and
/// `push` had nothing to send. No user edit was involved, and the section is
/// not one a push can act on anyway.
#[test]
fn a_child_summary_ending_in_a_space_is_not_a_change() {
    let ws = Ws::new();
    // Both sides: the parent's list is kept in step with the sub-task's summary (ADR-0046).
    ws.mutate_remote("PROJ-142", |issue| {
        issue["fields"]["subtasks"][0]["fields"]["summary"] =
            "Реализовать иерархию ".to_string().into();
    });
    ws.mutate_remote("PROJ-143", |issue| {
        issue["fields"]["summary"] = "Реализовать иерархию ".to_string().into();
    });
    ws.init();
    ws.json(&["pull"]);

    assert!(
        ws.json(&["status"])["dirty"].as_array().unwrap().is_empty(),
        "nothing was edited"
    );
    let diff = ws.json(&["diff"]);
    assert!(
        diff["issues"].as_array().unwrap().is_empty(),
        "the working copy matches its own base:\n{diff}"
    );
    assert_eq!(diff["stat"]["issues"], 0);
    let push = ws.json(&["push", "--dry-run"]);
    assert!(push["results"].as_array().unwrap().is_empty(), "{push}");

    let text = ws.read(ISSUE_FILE);
    assert!(
        text.contains("- [ ] PROJ-143 Реализовать иерархию\n"),
        "{text}"
    );
    ws.json(&["pull"]);
    assert_eq!(ws.read(ISSUE_FILE), text, "the second pull rewrote nothing");
}
