use crate::workspace::{journaled, Deployment, Ws, ISSUE_FILE};
use serde_json::{json, Value};

/// The same question asked of a create screen, where the failure would
/// otherwise be an issue that does not get made at all.
#[test]
fn a_field_the_create_screen_lacks_is_refused_before_the_issue_is_made() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.write_fixture(
        "createmeta-DC-Task.json",
        &serde_json::json!({"fields": {
            "summary": {"name": "Summary", "required": true, "operations": ["set"]},
            "description": {"name": "Description", "required": false, "operations": ["set"]},
        }}),
    );
    ws.init();
    ws.json(&["pull"]);

    ws.json(&[
        "create",
        "--summary",
        "Audit the bind account",
        "--type",
        "Task",
        "--priority",
        "High",
    ]);

    let dry = ws.json_code(&["push", "--dry-run"], 2);
    let shown = serde_json::to_string(&dry["results"][0]).unwrap();
    assert!(
        shown.contains("priority is not on the create screen"),
        "{shown}"
    );

    let journal = ws.path().join("calls.jsonl");
    ws.cmd(&["push", "--json"])
        .env("JIRED_FIXTURE_JOURNAL", &journal)
        .output()
        .unwrap();
    let sent = std::fs::read_to_string(&journal).unwrap_or_default();
    assert!(
        !sent.contains("\"/issue\""),
        "no issue should have been created:\n{sent}"
    );
}

#[test]
fn create_makes_a_local_issue_that_push_turns_into_a_real_one() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let report = ws.json(&[
        "create",
        "--summary",
        "Audit the SSO config",
        "--type",
        "Task",
        "-d",
        "Check every tenant.",
    ]);
    let temp_key = report["key"].as_str().unwrap().to_string();
    assert!(temp_key.starts_with("NEW-"), "{temp_key}");
    assert!(ws.path().join(report["file"].as_str().unwrap()).is_file());

    let status = ws.json(&["status"]);
    assert_eq!(status["new_issues"][0]["key"], temp_key);

    let dry = ws.json(&["push", "--dry-run"]);
    let op = &dry["results"][0]["ops"][0];
    assert_eq!(op["kind"], "create_issue");
    assert_eq!(op["request"]["body"]["fields"]["project"]["key"], "PROJ");
    assert_eq!(
        op["request"]["body"]["fields"]["summary"],
        "Audit the SSO config"
    );

    let push = ws.json(&["push"]);
    let result = &push["results"][0];
    assert_eq!(result["key"], temp_key);
    assert_eq!(result["ok"], true);
    let new_key = result["new_key"].as_str().expect("a real key was assigned");
    assert!(new_key.starts_with("PROJ-"), "{new_key}");

    assert!(!ws.path().join(report["file"].as_str().unwrap()).exists());
    let status = ws.json(&["status"]);
    assert_eq!(status["new_issues"], json!([]));
    assert_eq!(status["dirty"], json!([]));

    let number = new_key.rsplit('-').next().unwrap();
    let created = ws.read(&format!("PROJ-{number:0>4}. Audit the SSO config.md"));
    assert!(created.contains(&format!("key: {new_key}")));
    assert!(created.contains("Check every tenant."));
}

/// A create whose answer is lost may have made the issue. The next push asks
/// the server before creating, and finishes the one it finds: creating again
/// made a second issue every time a slow server timed out.
#[test]
fn a_create_whose_answer_was_lost_is_not_made_twice() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let report = ws.json(&["create", "--summary", "Audit the SSO config"]);
    let temp_key = report["key"].as_str().unwrap().to_string();

    ws.write_fixture(
        "faults.json",
        &serde_json::json!({
            "POST /issue": { "kind": "network", "message": "timed out", "lost": true }
        }),
    );
    let failed = ws.json_code(&["push"], 4);
    assert_eq!(failed["results"][0]["ok"], false, "{failed}");
    let pending = ws.json(&["status"])["pending_ops"].clone();
    assert_eq!(pending[0]["kind"], "create_issue", "{pending}");
    assert_eq!(pending[0]["status"], "pending", "{pending}");

    std::fs::remove_file(ws.fixtures.join("faults.json")).unwrap();
    let (push, calls) = journaled(&ws, &["push", "--resume"]);
    let creates = calls
        .iter()
        .filter(|c| c["method"] == "POST" && c["path"] == "/issue")
        .count();
    assert_eq!(creates, 0, "the issue was created again: {calls:?}");
    assert_eq!(push["results"][0]["key"], temp_key, "{push}");
    assert_eq!(push["results"][0]["ok"], true, "{push}");
    let new_key = push["results"][0]["new_key"].as_str().unwrap();
    let status = ws.json(&["status"]);
    assert!(
        status["new_issues"].as_array().unwrap().is_empty(),
        "{status}"
    );
    assert!(
        status["pending_ops"].as_array().unwrap().is_empty(),
        "{status}"
    );
    let number = new_key.rsplit('-').next().unwrap();
    assert!(ws
        .path()
        .join(format!("PROJ-{number:0>4}. Audit the SSO config.md"))
        .is_file());
}

/// The create went through and the re-read after it did not: the row has the
/// real key and the file is still the `NEW-` one. Nothing listed that state,
/// so the follow-ups were lost and a pull wrote a second file; the next push
/// finishes it.
#[test]
fn a_create_whose_re_read_failed_is_finished_by_the_next_push() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    ws.json(&["create", "--summary", "First"]);
    let first = ws.json(&["push"]);
    let first_key = first["results"][0]["new_key"].as_str().unwrap().to_string();
    let (project, number) = first_key.rsplit_once('-').unwrap();
    let next = format!("{project}-{}", number.parse::<u64>().unwrap() + 1);

    let created = ws.json(&["create", "--summary", "Second"]);
    let temp_file = created["file"].as_str().unwrap().to_string();
    ws.write_fixture(
        "faults.json",
        &serde_json::json!({ format!("GET /issue/{next}"): { "kind": "network", "message": "reset" } }),
    );
    let failed = ws.json_code(&["push"], 4);
    assert_eq!(failed["results"][0]["new_key"], next, "{failed}");
    assert!(ws.path().join(&temp_file).is_file());

    std::fs::remove_file(ws.fixtures.join("faults.json")).unwrap();
    let (push, calls) = journaled(&ws, &["push"]);
    assert!(
        !calls
            .iter()
            .any(|c| c["method"] == "POST" && c["path"] == "/issue"),
        "{calls:?}"
    );
    assert!(push["warnings"].to_string().contains(&next), "{push}");
    assert!(
        !ws.path().join(&temp_file).exists(),
        "the NEW- file is left behind"
    );
    let number = next.rsplit('-').next().unwrap();
    let file = ws.read(&format!("PROJ-{number:0>4}. Second.md"));
    assert!(file.contains(&format!("key: {next}")), "{file}");
    let status = ws.json(&["status"]);
    assert!(
        status["new_issues"].as_array().unwrap().is_empty(),
        "{status}"
    );
}

/// The same unfinished create, met by the commands in the order the live run
/// met it (F-021): `status` said nothing, `push --resume` found nothing to
/// resume, and `pull` wrote the issue a second file beside the `NEW-` one —
/// which then belonged to no row, was adopted as a new issue, and was created
/// a second time by the next push.
#[test]
fn an_unfinished_create_is_left_to_the_push_that_finishes_it() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    ws.json(&["create", "--summary", "First"]);
    let first = ws.json(&["push"]);
    let first_key = first["results"][0]["new_key"].as_str().unwrap().to_string();
    let (project, number) = first_key.rsplit_once('-').unwrap();
    let next = format!("{project}-{}", number.parse::<u64>().unwrap() + 1);

    let created = ws.json(&["create", "--summary", "Second"]);
    let temp_file = created["file"].as_str().unwrap().to_string();
    ws.write_fixture(
        "faults.json",
        &serde_json::json!({ format!("GET /issue/{next}"): { "kind": "network", "message": "reset" } }),
    );
    ws.json_code(&["push"], 4);
    std::fs::remove_file(ws.fixtures.join("faults.json")).unwrap();

    let status = ws.json(&["status"]);
    assert!(
        status["new_issues"].as_array().unwrap().is_empty(),
        "{status}"
    );
    assert!(status["warnings"].to_string().contains(&next), "{status}");

    let pulled = ws.json(&["pull"]);
    assert!(pulled["warnings"].to_string().contains(&next), "{pulled}");
    let number = next.rsplit('-').next().unwrap();
    let real_file = format!("PROJ-{number:0>4}. Second.md");
    assert!(
        !ws.path().join(&real_file).exists(),
        "pull wrote a second file beside the NEW- one"
    );
    assert!(ws.path().join(&temp_file).is_file());

    let (resumed, calls) = journaled(&ws, &["push", "--resume"]);
    assert!(
        !calls
            .iter()
            .any(|c| c["method"] == "POST" && c["path"] == "/issue"),
        "created a second time: {calls:?}"
    );
    assert!(resumed["warnings"].to_string().contains(&next), "{resumed}");
    assert!(!ws.path().join(&temp_file).exists());
    assert!(ws.read(&real_file).contains(&format!("key: {next}")));

    let dry = ws.json(&["push", "--dry-run"]);
    assert!(
        !dry.to_string().contains("create_issue"),
        "a second create is planned: {dry}"
    );
}

/// Everything the file says has to reach the server or be complained about.
/// `assignee` was handled for updates and simply absent from the create call,
/// so `diff` promised to send it, `push` reported clean success, and the value
/// was gone from the rewritten file with nothing saying so.
#[test]
fn creating_an_issue_sends_every_field_the_file_carries() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let report = ws.json(&["create", "--summary", "Audit the SSO config"]);
    let file = report["file"].as_str().unwrap().to_string();
    let text = ws
        .read(&file)
        .replace("labels: []", "labels:\n- regular")
        .replace("components: []", "components:\n- Auth")
        .replace("fix_versions: []", "fix_versions:\n- '2.1'")
        .replace(
            "url: ''",
            "url: ''\npriority: High\nassignee: '@[Ilya A](5b10a2ilya)'\nsprint: Sprint 43",
        );
    ws.write(&file, &text);

    let diff = ws.json(&["diff"]);
    let promised: Vec<&str> = diff["issues"][0]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["sendable"] == true)
        .map(|f| f["field"].as_str().unwrap())
        .collect();
    for field in ["priority", "assignee", "components", "labels"] {
        assert!(promised.contains(&field), "diff promised: {promised:?}");
    }

    let dry = ws.json(&["push", "--dry-run"]);
    let sent = &dry["results"][0]["ops"][0]["request"]["body"]["fields"];
    assert_eq!(sent["assignee"]["accountId"], "5b10a2ilya", "{sent}");
    assert_eq!(sent["priority"]["name"], "High");
    assert_eq!(sent["components"][0]["name"], "Auth");
    assert_eq!(sent["labels"][0], "regular");
    assert_eq!(sent["fixVersions"][0]["name"], "2.1");
    let kinds: Vec<&str> = dry["results"][0]["ops"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["kind"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        ["create_issue", "move_sprint"],
        "the sprint move is part of the plan"
    );

    let push = ws.json(&["push"]);
    assert_eq!(push["results"][0]["ok"], true, "{push}");
    let new_key = push["results"][0]["new_key"].as_str().unwrap().to_string();
    let ops: Vec<&str> = push["results"][0]["ops"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["kind"].as_str().unwrap())
        .collect();
    assert_eq!(ops, ["create_issue", "move_sprint"]);

    let number = new_key.rsplit('-').next().unwrap();
    let created = ws.read(&format!("PROJ-{number:0>4}. Audit the SSO config.md"));
    assert!(
        created.contains("assignee:"),
        "assignee is gone:\n{created}"
    );
    assert!(created.contains("priority: High"), "{created}");
    assert!(created.contains("Auth"), "{created}");
    assert!(created.contains("sprint: Sprint 43"), "{created}");
}

/// On Cloud an epic is the issue's parent. An `epic:` edit was warned about
/// as something jired cannot send, with a hint to set it in Jira — where it is
/// the parent — and `create --epic` sent no parent at all, so the issue was
/// made outside its epic (live run F-017, F-022).
#[test]
fn on_cloud_an_epic_is_sent_as_the_parent() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let text = ws
        .read(ISSUE_FILE)
        .replace("epic: PROJ-90", "epic: PROJ-150");
    ws.write(ISSUE_FILE, &text);
    let dry = ws.json(&["push", "--dry-run"]);
    let sent = &dry["results"][0]["ops"][0]["request"]["body"]["fields"];
    assert_eq!(
        sent["parent"],
        serde_json::json!({"key": "PROJ-150"}),
        "{dry}"
    );
    assert!(!dry["warnings"].to_string().contains("`epic`"), "{dry}");

    let created = ws.json(&[
        "create",
        "--summary",
        "Under the epic",
        "--epic",
        "PROJ-150",
        "--push",
        "--dry-run",
    ]);
    let body = created["push"]["results"][0]["ops"][0]["request"]["body"]["fields"].clone();
    assert_eq!(
        body["parent"],
        serde_json::json!({"key": "PROJ-150"}),
        "{created}"
    );
}

/// The field report: `create --sprint 17 … --push` sent no sprint, the plan
/// showed no move, and the issue landed in the backlog — `17` was written into
/// the file as typed and named no sprint. It now resolves to the sprint whose
/// name ends in it, the dry run shows the move, and the dry run leaves no
/// draft behind for a later push to create.
#[test]
fn create_resolves_its_sprint_and_a_dry_run_leaves_nothing() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    ws.write_fixture(
        "sprints.json",
        &serde_json::json!([
            {"id": "917", "name": "TSK Sprint 17", "state": "future", "board_id": "12"},
            {"id": "42", "name": "Sprint 42", "state": "active", "board_id": "12"},
        ]),
    );
    ws.json(&["fetch"]);

    let dry = ws.json(&[
        "create",
        "--summary",
        "Ship 1.0.0",
        "--sprint",
        "17",
        "--push",
        "--dry-run",
    ]);
    assert_eq!(dry["staged"], false, "{dry}");
    let ops = dry["push"]["results"][0]["ops"].as_array().unwrap();
    let kinds: Vec<&str> = ops.iter().map(|o| o["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["create_issue", "move_sprint"], "{dry}");
    assert_eq!(
        ops[1]["request"]["path"], "/rest/agile/1.0/sprint/917/issue",
        "{dry}"
    );
    assert!(
        !ws.path().join(dry["file"].as_str().unwrap()).exists(),
        "the draft the dry run planned from is gone"
    );
    let status = ws.json(&["status"]);
    assert!(
        status["new_issues"].as_array().unwrap().is_empty(),
        "{status}"
    );

    let staged = ws.json(&["create", "--summary", "Ship 1.0.0", "--sprint", "17"]);
    assert_eq!(staged["staged"], true);
    let text = ws.read(staged["file"].as_str().unwrap());
    assert!(text.contains("sprint: TSK Sprint 17"), "{text}");

    let err = ws.json_err(&["create", "--summary", "Nope", "--sprint", "99"], 2);
    assert!(err["message"].as_str().unwrap().contains("99"), "{err}");

    let file = staged["file"].as_str().unwrap();
    ws.write(file, &ws.read(file).replace("TSK Sprint 17", "Sprint 99"));
    let refused = ws.json_code(&["push", "--dry-run"], 2);
    assert_eq!(refused["results"][0]["ok"], false, "{refused}");
    assert!(
        refused["results"][0]["hint"]
            .as_str()
            .unwrap()
            .contains("TSK Sprint 17"),
        "{refused}"
    );
}

#[test]
fn create_requires_a_summary() {
    let ws = Ws::new();
    ws.init();
    let err = ws.json_err(&["create"], 7);
    assert_eq!(err["kind"], "missing_value");
}

#[test]
fn the_create_form_is_refused_rather_than_skipped_when_it_cannot_be_shown() {
    let ws = Ws::new();
    ws.init();
    let err = ws.json_err(&["create", "-i", "--summary", "Anything"], 7);
    assert_eq!(err["kind"], "missing_value");
    assert!(
        err["message"].as_str().unwrap().contains("terminal"),
        "{err}"
    );
}

#[test]
fn a_template_supplies_every_field_a_flag_did_not() {
    let ws = Ws::new();
    ws.init();
    std::fs::write(
        ws.path().join(".jired/templates/incident.md"),
        "---\nkey: NEW-000000\nid: ''\ntype: Bug\npriority: High\nlabels:\n- incident\n- auth\njired: {}\n---\n\n\
         ## Description\n\nWhat happened, and what it affected.\n",
    )
    .unwrap();

    let report = ws.json(&["create", "--template", "incident", "-s", "Login is down"]);
    assert_eq!(report["type"], "Bug");
    let file = ws.read(report["file"].as_str().unwrap());
    assert!(file.contains("priority: High"), "{file}");
    assert!(file.contains("- incident"), "{file}");
    assert!(file.contains("What happened"), "{file}");

    let overridden = ws.json(&[
        "create",
        "--template",
        "incident",
        "-s",
        "Login is slow",
        "--type",
        "Task",
    ]);
    assert_eq!(overridden["type"], "Task");
}

/// The same silence can meet a follow-up to a create, and the create cannot be
/// taken back — but the edit can still be kept. Rebuilding the file from the
/// server alone is how a checklist the plugin refused came back empty with a
/// success to show for it: base advanced over the edit and `status` called the
/// issue clean. What did not happen stays in the file, the issue is not `ok`,
/// and the op waits in the journal like a failed update's.
#[test]
fn a_swallowed_follow_up_to_a_create_fails_the_issue_and_keeps_the_edit() {
    let ws = Ws::new();
    ws.write_fixture(
        "ignored.json",
        &serde_json::json!(["POST /rest/agile/1.0/sprint/43/issue"]),
    );
    ws.init();
    ws.json(&["pull"]);
    ws.json(&[
        "create",
        "--summary",
        "Audit the SSO config",
        "--sprint",
        "Sprint 43",
    ]);

    let report = ws.json_code(&["push", "--yes"], 10);
    assert_eq!(report["summary"]["ok"], 0, "{report}");
    assert_eq!(report["summary"]["failed"], 1, "{report}");
    let result = &report["results"][0];
    assert_eq!(result["ok"], false, "{report}");
    assert_eq!(result["error_kind"], "unsupported_server", "{report}");
    let new_key = result["new_key"].as_str().expect("the issue was created");
    assert!(
        result["error"].as_str().unwrap().contains(new_key),
        "{report}"
    );
    let ops = result["ops"].as_array().unwrap();
    assert_eq!(ops[0]["kind"], "create_issue");
    assert_eq!(ops[0]["status"], "done", "{report}");
    assert_eq!(ops[1]["kind"], "move_sprint");
    assert_eq!(ops[1]["status"], "failed", "{report}");
    assert!(
        ops[1]["error"].as_str().unwrap().contains("Sprint 43"),
        "{report}"
    );

    let number = new_key.rsplit('-').next().unwrap();
    let file = format!("PROJ-{number:0>4}. Audit the SSO config.md");
    assert!(
        ws.read(&file).contains("sprint: Sprint 43"),
        "{}",
        ws.read(&file)
    );
    let status = ws.json(&["status"]);
    let dirty = status["dirty"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["key"] == new_key)
        .unwrap_or_else(|| panic!("{new_key} is not dirty: {status}"));
    assert!(
        dirty["fields"]
            .as_array()
            .unwrap()
            .contains(&Value::from("sprint")),
        "{status}"
    );
    let pending = status["pending_ops"].as_array().unwrap();
    assert!(
        pending
            .iter()
            .any(|op| op["issue_key"] == new_key && op["kind"] == "move_sprint"),
        "{status}"
    );

    let dry = ws.json(&["push", "--resume", "--dry-run"]);
    let kinds: Vec<&str> = dry["results"][0]["ops"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["kind"].as_str().unwrap())
        .collect();
    assert_eq!(dry["results"][0]["key"], new_key, "{dry}");
    assert_eq!(kinds, ["move_sprint"], "{dry}");
}

/// "Raise an issue in a sprint" was three steps and a YAML edit: create the
/// file, edit the frontmatter by hand, push. With the create call sending every
/// field, it is one command.
#[test]
fn create_takes_the_fields_an_issue_is_raised_with() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let report = ws.json(&[
        "create",
        "-s",
        "Ship SSO",
        "--assignee",
        "@[Ilya A](5b10a2ilya)",
        "--sprint",
        "Sprint 43",
        "--labels",
        "regular,auth",
        "--priority",
        "High",
        "--component",
        "Auth",
        "--set",
        "story_points=5",
        "--set",
        "customfield_10456=Platform",
    ]);
    let file = report["file"].as_str().unwrap();
    let text = ws.read(file);
    for expected in [
        "priority: High",
        "- regular",
        "- Auth",
        "story_points: 5",
        "sprint: Sprint 43",
        "customfield_10456: Platform",
    ] {
        assert!(text.contains(expected), "{expected} missing from\n{text}");
    }

    let dry = ws.json(&["push", "--dry-run"]);
    let sent = &dry["results"][0]["ops"][0]["request"]["body"]["fields"];
    assert_eq!(sent["priority"]["name"], "High");
    assert_eq!(sent["assignee"]["accountId"], "5b10a2ilya");
    assert_eq!(sent["components"][0]["name"], "Auth");
    assert_eq!(sent["labels"][0], "regular");
    let kinds: Vec<&str> = dry["results"][0]["ops"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["create_issue", "move_sprint"]);
}

/// A skeleton can live in the repository being worked on rather than having to
/// be copied into every workspace, and `--set` overrides what it said.
#[test]
fn a_template_can_be_a_path_and_set_overrides_it() {
    let ws = Ws::new();
    ws.init();

    ws.write(
        "skeleton.md",
        "---\ntype: Bug\npriority: Low\nlabels:\n- incident\njired: {}\n---\n\n         ## Description\n\nWhat happened?\n",
    );
    let report = ws.json(&[
        "create",
        "-s",
        "Login is down",
        "--template",
        "skeleton.md",
        "--set",
        "priority=Highest",
    ]);
    let text = ws.read(report["file"].as_str().unwrap());
    assert!(text.contains("type: Bug"), "the template's:\n{text}");
    assert!(text.contains("- incident"), "{text}");
    assert!(text.contains("What happened?"), "{text}");
    assert!(
        text.contains("priority: Highest"),
        "--set beats the template:\n{text}"
    );
}

#[test]
fn a_set_that_is_not_field_equals_value_is_refused() {
    let ws = Ws::new();
    ws.init();
    let err = ws.json_err(&["create", "-s", "x", "--set", "nonsense"], 2);
    assert!(
        err["message"].as_str().unwrap().contains("field=value"),
        "{err}"
    );
    let err = ws.json_err(&["create", "-s", "x", "--set", "nope=1"], 2);
    assert!(err["message"].as_str().unwrap().contains("`nope`"), "{err}");
}

/// "Create a task like PROJ-142" had no expression: the model had to be read
/// and its fields typed back one at a time.
#[test]
fn create_like_copies_the_shape_of_another_issue() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    ws.json(&["label", "add", "regular", "PROJ-142"]);

    let report = ws.json(&[
        "create",
        "-s",
        "[CARE] A new one",
        "--like",
        "PROJ-142",
        "--priority",
        "Low",
    ]);
    let text = ws.read(report["file"].as_str().unwrap());

    assert!(text.contains("type: Story"), "{text}");
    assert!(text.contains("- regular"), "{text}");
    assert!(text.contains("assignee:"), "{text}");
    assert!(text.contains("priority: Low"), "{text}");
    assert!(
        text.contains("summary: '[CARE] A new one'")
            || text.contains("summary: \"[CARE] A new one\"")
            || text.contains("summary: [CARE] A new one"),
        "{text}"
    );
    assert!(!text.contains("key: PROJ-142"), "{text}");
    assert!(!text.contains("status: In Progress"), "{text}");
    assert!(!text.contains("Repro confirmed"), "no comments:\n{text}");
}
