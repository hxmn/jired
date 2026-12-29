use crate::workspace::{Deployment, Ws, ISSUE_FILE};
use serde_json::{json, Value};

#[test]
fn transition_lists_what_the_workflow_allows() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let report = ws.json(&["transition", "PROJ-142", "--list"]);
    let names: Vec<&str> = report["transitions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["to_status"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"In Review"), "{names:?}");
    assert!(names.contains(&"Done"));
}

#[test]
fn transition_stages_a_status_change_and_push_applies_it() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let report = ws.json(&["transition", "PROJ-142", "--to", "In Review"]);
    assert_eq!(report["to"], "In Review");
    let staged = &report["issues"][0];
    assert_eq!(staged["key"], "PROJ-142");
    assert_eq!(staged["transition_id"], "31");
    assert_eq!(staged["changed"], true);
    assert!(ws.read(ISSUE_FILE).contains("status: In Review"));

    let status = ws.json(&["status"]);
    let staged = &status["staged_transitions"][0];
    assert_eq!(staged["key"], "PROJ-142");
    assert_eq!(staged["to"], "In Review");
    assert_eq!(staged["from"], "In Progress");

    let push = ws.json(&["push"]);
    let ops = push["results"][0]["ops"].as_array().unwrap();
    assert!(ops
        .iter()
        .any(|o| o["kind"] == "transition" && o["status"] == "done"));
    assert_eq!(ws.json(&["status"])["dirty"], json!([]));
}

/// Closing out a sprint is a dozen tickets moving to one status, which is why
/// `list --keys` documents itself as something to pipe — into this, mostly.
/// One command, one push, and an issue whose workflow cannot get there is a
/// warning beside the ones that moved rather than a reason none of them did.
#[test]
fn transition_moves_several_issues_and_a_stuck_one_does_not_stop_the_rest() {
    let ws = Ws::new();
    ws.write_fixture(
        "transitions-PROJ-143.json",
        &serde_json::json!([
            { "id": "21", "name": "Start Progress", "to_status": "In Progress",
              "to_status_id": "3", "required_fields": [] },
        ]),
    );
    ws.init();
    ws.json(&["pull"]);

    let report = ws.json(&[
        "transition",
        "PROJ-142",
        "PROJ-143",
        "PROJ-150",
        "--to",
        "Done",
    ]);
    let staged = report["issues"].as_array().unwrap();
    let keys: Vec<&str> = staged.iter().map(|s| s["key"].as_str().unwrap()).collect();
    assert_eq!(keys, ["PROJ-142", "PROJ-150"], "{report}");
    assert!(staged.iter().all(|s| s["changed"] == true), "{report}");

    let push = ws.json(&["push"]);
    assert_eq!(push["summary"]["ok"], 2, "{push}");
    for result in push["results"].as_array().unwrap() {
        assert!(
            result["ops"]
                .as_array()
                .unwrap()
                .iter()
                .any(|o| o["kind"] == "transition" && o["status"] == "done"),
            "{push}"
        );
    }
    assert!(ws
        .read("PROJ-0143. Add integration test.md")
        .contains("status: To Do"));
}

/// With every issue named unable to move, there is nothing to stage and the
/// command fails the way the single-issue refusal always has.
#[test]
fn a_transition_no_issue_can_make_is_an_error_not_a_quiet_success() {
    let ws = Ws::new();
    ws.write_fixture(
        "transitions.json",
        &serde_json::json!([
            { "id": "21", "name": "Start Progress", "to_status": "In Progress",
              "to_status_id": "3", "required_fields": [] },
        ]),
    );
    ws.init();
    ws.json(&["pull"]);

    let err = ws.json_err(&["transition", "PROJ-143", "PROJ-150", "--to", "Done"], 2);
    assert_eq!(err["kind"], "usage", "{err}");
    assert!(
        err["message"].as_str().unwrap().contains("no transition"),
        "{err}"
    );
}

#[test]
fn an_impossible_transition_is_refused_with_the_available_ones() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let err = ws.json_err(&["transition", "PROJ-142", "--to", "Teleported"], 2);
    assert_eq!(err["kind"], "usage");
    let available = err["details"]["available"].as_array().unwrap();
    assert!(available.contains(&Value::from("Done")), "{available:?}");
    assert!(ws.read(ISSUE_FILE).contains("status: In Progress"));
}

#[test]
fn a_transition_needing_fields_says_which_ones() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let err = ws.json_err(&["transition", "PROJ-142", "--to", "Closed"], 2);
    assert_eq!(
        err["details"]["required"].as_array().unwrap(),
        &vec![Value::from("resolution")]
    );
    assert!(err["hint"]
        .as_str()
        .unwrap()
        .contains("--field resolution="));
}

#[test]
fn assign_me_uses_the_authenticated_account() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let report = ws.json(&["assign", "PROJ-142", "--me"]);
    assert_eq!(report["assignee"], "@[Ilya A](5b10a2ilya)");
    assert_eq!(report["issues"][0]["key"], "PROJ-142");
    assert!(ws.read(ISSUE_FILE).contains("5b10a2ilya"));
}

/// Handing work over is rarely about one ticket, and `list --keys` pipes here.
/// Staged like `label` across the lot: one entry per file written, an issue
/// that already has the assignee reported rather than staged.
#[test]
fn assign_stages_several_issues_at_once() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let report = ws.json(&["assign", "PROJ-142", "PROJ-143", "--me"]);
    let staged = report["issues"].as_array().unwrap();
    assert_eq!(staged.len(), 2, "{report}");
    assert_eq!(staged[0]["key"], "PROJ-142");
    assert_eq!(staged[0]["changed"], false, "{report}");
    assert_eq!(staged[1]["key"], "PROJ-143");
    assert_eq!(staged[1]["changed"], true, "{report}");
    assert!(ws
        .read("PROJ-0143. Add integration test.md")
        .contains("5b10a2ilya"));

    let status = ws.json(&["status"]);
    let dirty: Vec<&str> = status["dirty"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["key"].as_str().unwrap())
        .collect();
    assert_eq!(dirty, ["PROJ-143"], "{status}");
}

/// Assigning is not editing: Jira gives the assignee a route of its own because
/// it is its own permission, and an instance whose edit screen does not carry
/// `assignee` — a normal configuration — refuses the field update while
/// accepting the route. So the change travels as its own call on both
/// deployments, and never inside a `fields` payload.
#[test]
fn an_assignee_edit_is_its_own_call_on_the_assignee_route() {
    for deployment in [Deployment::Cloud, Deployment::DataCenter] {
        let ws = Ws::of(deployment);
        let (who, field) = match deployment {
            Deployment::Cloud => ("5b1af9jane", "accountId"),
            Deployment::DataCenter => ("jane", "name"),
        };
        ws.write_fixture(
            "users.json",
            &serde_json::json!([{"id": who, "display_name": "Jane D"}]),
        );
        ws.init();
        ws.json(&["pull"]);
        let key = deployment.key();

        ws.json(&["assign", key, "--user", who]);

        let dry = ws.json(&["push", "--dry-run"]);
        let op = &dry["results"][0]["ops"][0];
        assert_eq!(op["kind"], "assign", "{deployment:?}: {dry}");
        assert_eq!(op["request"]["method"], "PUT");
        assert_eq!(op["request"]["path"], "/issue/{key}/assignee");
        assert_eq!(op["request"]["body"][field], who);

        let journal = ws.path().join("calls.jsonl");
        let out = ws
            .cmd(&["push", "--json"])
            .env("JIRED_FIXTURE_JOURNAL", &journal)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{deployment:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );

        let calls: Vec<Value> = std::fs::read_to_string(&journal)
            .unwrap()
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect();
        assert!(
            calls.iter().any(|c| c["method"] == "PUT"
                && c["path"] == format!("/issue/{key}/assignee")
                && c["body"][field] == who),
            "{deployment:?}: no call to the assignee route in {calls:#?}"
        );
        assert!(
            !calls
                .iter()
                .any(|c| c["body"]["fields"].get("assignee").is_some()),
            "{deployment:?}: the assignee was smuggled into a field payload: {calls:#?}"
        );
    }
}

/// A 2xx is not evidence. Jira answers success to writes it does not make, and
/// an assignee is refused for a permission as readily as a parent is — so the
/// re-read is asked, and a push that did not happen fails rather than reporting
/// a change the file no longer shows.
#[test]
fn an_assignee_the_server_did_not_apply_fails_the_push() {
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
    let report = ws.json_code(&["push"], 10);

    let result = &report["results"][0];
    assert_eq!(result["ok"], false, "{report}");
    let error = serde_json::to_string(result).unwrap();
    assert!(
        error.contains("the assignee is still"),
        "the failure has to name what the server did not do: {error}"
    );
    assert!(
        ws.read(Deployment::DataCenter.issue_file())
            .contains("jane"),
        "{report}"
    );
}

/// The fields go first and the assignee follows, because they are two calls and
/// the order is the one `push` promises: everything an ordinary field update
/// can carry is already sent when the separate routes start.
#[test]
fn a_mixed_edit_sends_the_fields_then_the_assignee() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.write_fixture(
        "users.json",
        &serde_json::json!([{"id": "jane", "display_name": "Jane D"}]),
    );
    ws.init();
    ws.json(&["pull"]);

    let file = Deployment::DataCenter.issue_file();
    let text = ws.read(file);
    assert!(text.contains("priority: High"), "{text}");
    ws.write(file, &text.replace("priority: High", "priority: Low"));
    ws.json(&["assign", "DC-77", "--user", "jane"]);

    let dry = ws.json(&["push", "--dry-run"]);
    let kinds: Vec<&str> = dry["results"][0]["ops"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["update_fields", "assign"], "{dry}");
}

/// Assignment is a permission, held per project and per issue-security level,
/// so the users who can be assigned an issue are fewer than the users who
/// exist. Searching the whole directory offered names the server would then
/// refuse — a failure that arrives one push later, on someone else's screen.
#[test]
fn assign_searches_the_users_who_can_be_assigned_the_issue() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.write_fixture(
        "users.json",
        &serde_json::json!([
            {"id": "jane", "display_name": "Jane D"},
            {"id": "bob", "display_name": "Bob R"},
        ]),
    );
    ws.write_fixture(
        "assignable-DC-77.json",
        &serde_json::json!([{"id": "jane", "display_name": "Jane D"}]),
    );
    ws.init();
    ws.json(&["pull"]);

    let err = ws.json_err(&["assign", "DC-77", "--user", "bo"], 2);
    assert!(
        err["message"].as_str().unwrap().contains("no user matches"),
        "{err}"
    );

    let report = ws.json(&["assign", "DC-77", "--user", "ja"]);
    assert_eq!(report["assignee"], "@[Jane D](jane)");
}

#[test]
fn assign_none_clears_the_field_and_pushes_a_null() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    ws.json(&["assign", "PROJ-142", "--none"]);
    assert!(!ws.read(ISSUE_FILE).contains("assignee:"));

    let push = ws.json(&["push", "--dry-run"]);
    let op = &push["results"][0]["ops"][0];
    // The null goes on the id: a bare `null` is how a `fields` payload clears (SPEC-0013).
    assert_eq!(op["kind"], "assign", "{push}");
    assert_eq!(op["request"]["path"], "/issue/{key}/assignee");
    assert_eq!(
        op["request"]["body"],
        serde_json::json!({"accountId": null})
    );
}
