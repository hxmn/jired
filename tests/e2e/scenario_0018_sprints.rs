use crate::workspace::{Deployment, Ws, ISSUE_FILE};
use serde_json::{json, Value};

/// The field report: sprint ids ran two ahead of the names, so `--sprint 17`
/// was id 17, `TSK Спринт 15` — and would still have been once `TSK Спринт
/// 17` existed. A number that names one sprint by id and another by name is
/// refused, naming both; `id:17` and the full name say which.
#[test]
fn a_sprint_number_that_is_one_sprint_s_id_and_another_s_name_is_refused() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    ws.write_fixture(
        "sprints.json",
        &serde_json::json!([
            {"id": "17", "name": "TSK Спринт 15", "state": "active", "board_id": "12"},
            {"id": "19", "name": "TSK Спринт 17", "state": "future", "board_id": "12"},
        ]),
    );
    ws.json(&["fetch"]);

    let err = ws.json_err(&["sprint", "add", "PROJ-142", "--sprint", "17"], 2);
    let known = err["details"]["known"].to_string();
    assert!(
        known.contains("TSK Спринт 15") && known.contains("TSK Спринт 17"),
        "{err}"
    );
    assert!(err["hint"].as_str().unwrap().contains("id:17"), "{err}");

    let by_id = ws.json(&["sprint", "add", "PROJ-142", "--sprint", "id:17"]);
    assert_eq!(by_id["sprint"]["name"], "TSK Спринт 15", "{by_id}");
    let by_name = ws.json(&["sprint", "add", "PROJ-150", "--sprint", "TSK Спринт 17"]);
    assert_eq!(by_name["sprint"]["id"], "19", "{by_name}");
    let one = ws.json(&["sprint", "add", "PROJ-143", "--sprint", "15"]);
    assert_eq!(one["sprint"]["id"], "17", "{one}");
}

/// The Sprint field is read-only on most instances, so a move is a board call
/// rather than a field update.
#[test]
fn changing_the_sprint_moves_the_issue_between_boards() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    assert!(ws.read(ISSUE_FILE).contains("sprint: Sprint 42"));

    let text = ws
        .read(ISSUE_FILE)
        .replace("sprint: Sprint 42", "sprint: Sprint 43");
    ws.write(ISSUE_FILE, &text);

    let dry = ws.json(&["push", "--dry-run"]);
    let op = &dry["results"][0]["ops"][0];
    assert_eq!(op["kind"], "move_sprint");
    assert_eq!(op["request"]["path"], "/rest/agile/1.0/sprint/43/issue");

    ws.json(&["push"]);
    ws.json(&["pull"]);
    assert!(
        ws.read(ISSUE_FILE).contains("sprint: Sprint 43"),
        "the server moved it and the pull saw it"
    );
    assert_eq!(ws.json(&["status"])["dirty"], json!([]));
}

/// Removing the line is how a file says "put it back in the backlog".
#[test]
fn clearing_the_sprint_moves_the_issue_to_the_backlog() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let text = ws.read(ISSUE_FILE).replace("sprint: Sprint 42\n", "");
    ws.write(ISSUE_FILE, &text);

    let dry = ws.json(&["push", "--dry-run"]);
    let op = &dry["results"][0]["ops"][0];
    assert_eq!(op["kind"], "move_sprint");
    assert_eq!(op["request"]["path"], "/rest/agile/1.0/backlog/issue");

    ws.json(&["push"]);
    ws.json(&["pull"]);
    assert!(
        !ws.read(ISSUE_FILE).contains("sprint:"),
        "{}",
        ws.read(ISSUE_FILE)
    );
}

/// Jira's Sprint field is a list, and an issue that rolls over stays in the
/// sprint it came from as well as the one it moved to.
#[test]
fn an_issue_in_several_sprints_keeps_all_of_them() {
    let ws = Ws::new();
    ws.mutate_remote("PROJ-142", |issue| {
        issue["fields"]["customfield_10020"] = serde_json::json!([
            {"id": 41, "name": "Sprint 41", "state": "closed"},
            {"id": 42, "name": "Sprint 42", "state": "active"},
        ]);
    });
    ws.init();
    ws.json(&["pull"]);

    let text = ws.read(ISSUE_FILE);
    assert!(text.contains("sprint:\n- Sprint 41\n- Sprint 42"), "{text}");

    assert!(ws.path().join("sprints/Sprint 42").is_dir());
    assert!(!ws.path().join("sprints/Sprint 41").exists());
    ws.json(&["config", "set", "sprints.include_closed", "true"]);
    ws.json(&["doctor", "--regroup"]);
    assert!(
        ws.path()
            .join("sprints/Sprint 41")
            .join(ISSUE_FILE)
            .exists(),
        "a rolled-over issue belongs in the sprint it came from too"
    );

    let text = text.replace(
        "sprint:\n- Sprint 41\n- Sprint 42",
        "sprint:\n- Sprint 41\n- Sprint 42\n- Sprint 43",
    );
    ws.write(ISSUE_FILE, &text);
    let dry = ws.json(&["push", "--dry-run"]);
    let op = &dry["results"][0]["ops"][0];
    assert_eq!(op["kind"], "move_sprint");
    assert_eq!(op["request"]["path"], "/rest/agile/1.0/sprint/43/issue");
    assert_eq!(op["summary"], "Sprint 42 → Sprint 43");
}

/// Which sprints an issue has been through is the server's record of what
/// happened; no API rewrites it, so nothing is sent and it is said out loud.
#[test]
fn editing_sprint_history_is_reported_rather_than_attempted() {
    let ws = Ws::new();
    ws.mutate_remote("PROJ-142", |issue| {
        issue["fields"]["customfield_10020"] = serde_json::json!([
            {"id": 41, "name": "Sprint 41", "state": "closed"},
            {"id": 42, "name": "Sprint 42", "state": "active"},
        ]);
    });
    ws.init();
    ws.json(&["pull"]);

    let text = ws.read(ISSUE_FILE).replace("- Sprint 41\n", "");
    ws.write(ISSUE_FILE, &text);

    let report = ws.json(&["push"]);
    assert!(
        report["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w.as_str().unwrap().contains("history")),
        "{report}"
    );
    assert_eq!(report["results"], json!([]));
}

/// A name no board knows cannot be resolved to an id, and guessing would move
/// the issue somewhere nobody asked for. Refused at plan time, exit 2: a
/// warning beside exit 0 was read as the move having happened.
#[test]
fn a_sprint_the_workspace_does_not_know_is_refused_rather_than_guessed() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let text = ws
        .read(ISSUE_FILE)
        .replace("sprint: Sprint 42", "sprint: Sprint 99");
    ws.write(ISSUE_FILE, &text);

    let report = ws.json_code(&["push"], 2);
    let result = &report["results"][0];
    assert_eq!(result["ok"], false, "{report}");
    assert!(
        result["error"].as_str().unwrap().contains("Sprint 99"),
        "{report}"
    );
    assert!(
        result["ops"].as_array().unwrap().is_empty(),
        "nothing was sent"
    );
    assert!(ws.read(ISSUE_FILE).contains("sprint: Sprint 99"));
}

/// A sprint has no file to stage it in, so `sprint create` is a write that goes
/// straight to the server — and the sprint it made is in the listing after.
#[test]
fn creating_a_sprint_puts_it_on_the_board() {
    let ws = Ws::new();
    ws.init();

    let out = ws.json(&[
        "sprint",
        "create",
        "Sprint 44",
        "--board",
        "12",
        "--start",
        "2026-09-01T09:00:00Z",
        "--end",
        "2026-09-15T09:00:00Z",
        "--goal",
        "Ship SSO.",
    ]);
    assert_eq!(out["schema"], "jired/sprint-create/1");
    assert_eq!(out["dry_run"], false);
    assert_eq!(out["sprint"]["name"], "Sprint 44");
    assert_eq!(out["sprint"]["state"], "future");
    assert_eq!(out["sprint"]["board_id"], "12");
    assert_eq!(out["board"]["name"], "Platform Board");
    assert_eq!(out["request"]["path"], "/rest/agile/1.0/sprint");
    assert_eq!(out["request"]["body"]["originBoardId"], 12);
    assert_eq!(out["request"]["body"]["startDate"], "2026-09-01T09:00:00Z");
    assert_eq!(out["request"]["body"]["goal"], "Ship SSO.");

    let listed = ws.json(&["sprints", "--board", "12"]);
    let names: Vec<&str> = listed["sprints"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"Sprint 44"), "{names:?}");
}

/// One board is not a choice, so it does not have to be named — and the name is
/// then the only thing the command needs.
#[test]
fn a_project_with_one_board_needs_no_board_flag() {
    let ws = Ws::new();
    ws.init();

    let out = ws.json(&["sprint", "create", "Hardening week"]);
    assert_eq!(out["board"]["id"], "12");
    assert_eq!(out["sprint"]["name"], "Hardening week");
    assert!(out["request"]["body"].get("startDate").is_none(), "{out}");
    assert_eq!(out["sprint"]["start_date"], Value::Null);
}

/// A board can be named the way a person has it rather than as an id.
#[test]
fn a_board_can_be_named_instead_of_numbered() {
    let ws = Ws::new();
    ws.init();

    let out = ws.json(&["sprint", "create", "Sprint 44", "--board", "platform board"]);
    assert_eq!(out["board"]["id"], "12");

    let err = ws.json_err(&["sprint", "create", "Sprint 45", "--board", "Nope"], 2);
    assert!(err["message"]
        .as_str()
        .unwrap()
        .contains("no board called `Nope`"));
    assert!(err["hint"]
        .as_str()
        .unwrap()
        .contains("Platform Board (12)"));
}

/// The same escape hatch `push` offers, for the same reason: this one cannot be
/// reviewed with `diff` first.
#[test]
fn a_dry_run_prints_the_call_and_sends_nothing() {
    let ws = Ws::new();
    ws.init();

    let out = ws.json(&["sprint", "create", "Sprint 44", "--dry-run"]);
    assert_eq!(out["dry_run"], true);
    assert_eq!(out["sprint"], Value::Null);
    assert_eq!(out["request"]["body"]["name"], "Sprint 44");

    let listed = ws.json(&["sprints", "--board", "12", "--all"]);
    assert_eq!(
        listed["sprints"].as_array().unwrap().len(),
        3,
        "the fixture's three sprints, and nothing new"
    );
}

/// Every complaint the form makes with the cursor on the field is one the
/// flags-only path has to make too.
#[test]
fn the_values_a_sprint_cannot_do_without_are_checked_without_a_terminal() {
    let ws = Ws::new();
    ws.init();

    let err = ws.json_err(&["sprint", "create"], 7);
    assert_eq!(err["kind"], "missing_value");
    assert!(err["message"]
        .as_str()
        .unwrap()
        .contains("a name is required"));

    let err = ws.json_err(&["sprint", "create", "Sprint 44", "--start", "tuesday"], 2);
    assert!(err["message"]
        .as_str()
        .unwrap()
        .contains("`tuesday` is not a date"));

    // Jira silently drops an end date sent without a start date (SPEC-0013).
    let err = ws.json_err(&["sprint", "create", "S", "--end", "2026-09-15"], 2);
    assert!(err["message"]
        .as_str()
        .unwrap()
        .contains("an end date needs a start date"));

    let err = ws.json_err(
        &[
            "sprint",
            "create",
            "S",
            "--start",
            "2026-09-15",
            "--end",
            "2026-09-01",
        ],
        2,
    );
    assert!(err["message"]
        .as_str()
        .unwrap()
        .contains("ends before it starts"));
}

/// The sprint is in the local cache the moment it exists, so an issue can be
/// moved into it without a fetch in between.
#[test]
fn a_new_sprint_can_be_used_before_the_next_fetch() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let created = ws.json(&["sprint", "create", "Sprint 44"]);
    let id = created["sprint"]["id"].as_str().unwrap().to_string();

    let text = ws
        .read(ISSUE_FILE)
        .replace("sprint: Sprint 42", "sprint: Sprint 44");
    ws.write(ISSUE_FILE, &text);

    let push = ws.json(&["push", "--dry-run"]);
    let op = &push["results"][0]["ops"][0];
    assert_eq!(op["kind"], "move_sprint");
    assert_eq!(
        op["request"]["path"],
        format!("/rest/agile/1.0/sprint/{id}/issue")
    );
}

/// The scriptable equivalent of editing `sprint:` by hand: it stages, the way
/// `transition` and `assign` do, so it shows up in `status` and `diff` and goes
/// out through the normal push.
#[test]
fn sprint_add_stages_the_move_on_every_issue_named() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let out = ws.json(&[
        "sprint",
        "add",
        "PROJ-142",
        "PROJ-150",
        "--sprint",
        "Sprint 43",
    ]);
    assert_eq!(out["schema"], "jired/sprint-move/1");
    assert_eq!(out["sprint"]["id"], "43");
    assert_eq!(out["sprint"]["name"], "Sprint 43");
    assert_eq!(out["pushed"], false);
    assert_eq!(out["staged"], true);
    assert_eq!(out["next"], "jired push PROJ-142 PROJ-150");
    let keys: Vec<&str> = out["issues"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["key"].as_str().unwrap())
        .collect();
    assert_eq!(keys, ["PROJ-142", "PROJ-150"]);

    let text = ws.read(ISSUE_FILE);
    assert!(
        text.contains("sprint:\n- Sprint 42\n- Sprint 43"),
        "the sprint it came from is kept:\n{text}"
    );

    assert_eq!(ws.json(&["status"])["dirty"].as_array().unwrap().len(), 2);
    let dry = ws.json(&["push", "--dry-run"]);
    let op = &dry["results"][0]["ops"][0];
    assert_eq!(op["kind"], "move_sprint");
    assert_eq!(op["request"]["path"], "/rest/agile/1.0/sprint/43/issue");
}

/// A sprint can be named the way the board has it or by the id the listing
/// shows, and a name no board knows is an error here rather than a warning
/// after the push has already skipped it.
#[test]
fn sprint_add_takes_a_name_or_an_id_and_refuses_neither() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let by_id = ws.json(&["sprint", "add", "PROJ-142", "--sprint", "43"]);
    assert_eq!(by_id["sprint"]["name"], "Sprint 43");
    let lower = ws.json(&["sprint", "add", "PROJ-150", "--sprint", "sprint 43"]);
    assert_eq!(lower["sprint"]["name"], "Sprint 43");
    assert!(ws
        .read("PROJ-0150. Rotate IdP certificate.md")
        .contains("Sprint 43"));

    let err = ws.json_err(&["sprint", "add", "PROJ-142", "--sprint", "Sprint 99"], 2);
    assert!(err["message"]
        .as_str()
        .unwrap()
        .contains("`Sprint 99` is not a sprint this workspace knows"));
    assert!(err["hint"].as_str().unwrap().contains("Sprint 43"));
}

/// Already being where you are being sent is not a change, and must not stage
/// an edit that `push` would then have to explain away.
#[test]
fn sprint_add_says_so_when_the_issue_is_already_there() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let out = ws.json(&["sprint", "add", "PROJ-142", "--sprint", "Sprint 42"]);
    assert_eq!(out["issues"][0]["changed"], false);
    assert!(
        ws.json(&["status"])["dirty"].as_array().unwrap().is_empty(),
        "nothing was staged"
    );
}

/// Removing them all is how a file says "the backlog".
#[test]
fn sprint_remove_sends_the_issue_back_to_the_backlog() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let out = ws.json(&["sprint", "remove", "PROJ-142", "--push"]);
    assert_eq!(out["sprint"], Value::Null);
    assert_eq!(out["pushed"], true);
    assert_eq!(out["staged"], false);
    assert_eq!(out["next"], Value::Null);
    let op = &out["push"]["results"][0]["ops"][0];
    assert_eq!(op["kind"], "move_sprint");
    assert_eq!(op["status"], "done");
    assert!(!ws.read(ISSUE_FILE).contains("sprint:"));
}

/// Creating a sprint is almost always followed by filling it, so it can be done
/// in one command.
#[test]
fn a_sprint_can_be_created_and_seeded_in_one_go() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let out = ws.json(&[
        "sprint",
        "create",
        "Sprint 44",
        "--issues",
        "PROJ-142,PROJ-150",
        "--push",
    ]);
    assert_eq!(out["issues"].as_array().unwrap().len(), 2);
    assert_eq!(out["push"]["results"][0]["ok"], true);
    assert_eq!(out["push"]["results"][0]["ops"][0]["kind"], "move_sprint");
    assert_eq!(out["push"]["results"][0]["ops"][0]["status"], "done");
    assert!(ws.read(ISSUE_FILE).contains("sprint: Sprint 44"));

    let id = out["sprint"]["id"].as_str().unwrap().to_string();
    ws.json(&["pull"]);
    assert!(
        ws.path().join("sprints/Sprint 44").is_dir(),
        "sprint {id} should have a grouping folder now"
    );
}

/// Starting a sprint is one merging POST, and the fields it does not name are
/// the ones the sprint keeps.
#[test]
fn starting_a_sprint_sets_its_state_and_leaves_the_rest_alone() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["fetch"]);

    ws.json(&["sprint", "close", "Sprint 42"]);

    let out = ws.json(&["sprint", "start", "Sprint 43", "--goal", "Ship SSO."]);
    assert_eq!(out["schema"], "jired/sprint-update/1");
    assert_eq!(out["dry_run"], false);
    assert_eq!(out["request"]["path"], "/rest/agile/1.0/sprint/43");
    assert_eq!(out["request"]["body"]["state"], "active");
    assert_eq!(out["request"]["body"]["goal"], "Ship SSO.");
    // What is not sent is what the sprint keeps, so dates are not resent (ADR-0050).
    assert!(out["request"]["body"].get("startDate").is_none(), "{out}");
    assert_eq!(out["sprint"]["state"], "active");
    assert_eq!(out["sprint"]["goal"], "Ship SSO.");
    assert_eq!(out["sprint"]["start_date"], "2026-08-24T09:00:00Z");

    let listed = ws.json(&["sprints", "--board", "12"]);
    let started = listed["sprints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == "43")
        .unwrap()
        .clone();
    assert_eq!(started["state"], "active");
}

/// Both of the 400s Jira answers without saying why, caught while the command
/// is still on screen.
#[test]
fn a_sprint_jira_would_refuse_to_start_is_refused_here() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["fetch"]);

    let err = ws.json_err(&["sprint", "start", "Sprint 43"], 2);
    assert!(
        err["message"]
            .as_str()
            .unwrap()
            .contains("already running Sprint 42"),
        "{err}"
    );
    assert!(err["hint"].as_str().unwrap().contains("sprint close"));

    ws.json(&["sprint", "close", "Sprint 42"]);

    let made = ws.json(&["sprint", "create", "Hardening week"]);
    let id = made["sprint"]["id"].as_str().unwrap().to_string();
    let err = ws.json_err(&["sprint", "start", &id], 2);
    assert!(
        err["message"].as_str().unwrap().contains("no start or end"),
        "{err}"
    );

    let out = ws.json(&[
        "sprint",
        "start",
        &id,
        "--start",
        "2026-09-01T09:00:00Z",
        "--end",
        "2026-09-15T09:00:00Z",
    ]);
    assert_eq!(out["request"]["body"]["startDate"], "2026-09-01T09:00:00Z");
    assert_eq!(out["sprint"]["state"], "active");

    let err = ws.json_err(&["sprint", "start", &id], 2);
    assert!(err["message"].as_str().unwrap().contains("already running"));
    assert_eq!(err["details"]["sprint_id"], id);
}

/// The field the report could not reach at all: a goal on a sprint that exists.
#[test]
fn a_sprints_goal_and_dates_can_be_changed_after_it_is_made() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["fetch"]);

    let out = ws.json(&["sprint", "edit", "Sprint 43", "--goal", "Ship the fluids."]);
    assert_eq!(out["schema"], "jired/sprint-update/1");
    assert_eq!(out["request"]["path"], "/rest/agile/1.0/sprint/43");
    assert_eq!(out["request"]["body"]["goal"], "Ship the fluids.");
    assert!(out["request"]["body"].get("state").is_none(), "{out}");
    assert_eq!(out["sprint"]["goal"], "Ship the fluids.");
    assert_eq!(
        out["sprint"]["state"], "future",
        "editing does not start it"
    );

    let cleared = ws.json(&["sprint", "edit", "43", "--goal", ""]);
    assert_eq!(cleared["request"]["body"]["goal"], "");
    assert_eq!(cleared["sprint"]["goal"], Value::Null);

    let renamed = ws.json(&["sprint", "edit", "43", "--name", "Sprint 43a"]);
    assert_eq!(renamed["sprint"]["name"], "Sprint 43a");

    let err = ws.json_err(&["sprint", "edit", "43", "--name", ""], 2);
    assert!(err["message"]
        .as_str()
        .unwrap()
        .contains("cannot be renamed to nothing"));

    let err = ws.json_err(&["sprint", "edit", "43"], 7);
    assert_eq!(err["kind"], "missing_value");
    assert!(err["message"]
        .as_str()
        .unwrap()
        .contains("nothing to change"));

    let err = ws.json_err(&["sprint", "edit", "43", "--end", "2026-01-01"], 2);
    assert!(err["message"]
        .as_str()
        .unwrap()
        .contains("ends before it starts"));
}

/// Closing a sprint in the UI left nine issues pointing at a closed sprint with
/// no carry-over, and no way to see it. This is both halves of that.
#[test]
fn closing_a_sprint_names_what_it_would_strand_and_can_carry_it_over() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    ws.json(&[
        "sprint",
        "add",
        "PROJ-150",
        "--sprint",
        "Sprint 42",
        "--push",
    ]);
    ws.json(&["transition", "PROJ-150", "--to", "Done", "--push"]);
    ws.json(&["pull"]);

    let seen = ws.json(&["sprint", "close", "Sprint 42", "--dry-run"]);
    assert_eq!(seen["schema"], "jired/sprint-close/1");
    assert_eq!(seen["dry_run"], true);
    assert_eq!(seen["closed"], false);
    assert_eq!(seen["carried_to"], Value::Null);
    let stranded: Vec<&str> = seen["incomplete"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["key"].as_str().unwrap())
        .collect();
    assert_eq!(
        stranded,
        ["PROJ-142"],
        "the issue that is Done is finished and stays put"
    );
    assert_eq!(seen["request"]["path"], "/rest/agile/1.0/sprint/42");
    assert_eq!(seen["request"]["body"]["state"], "closed");
    assert_eq!(
        ws.json(&["sprints", "--board", "12"])["sprints"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == "42")
            .unwrap()["state"],
        "active"
    );

    let out = ws.json(&[
        "sprint",
        "close",
        "Sprint 42",
        "--move-incomplete-to",
        "Sprint 43",
    ]);
    assert_eq!(out["closed"], true);
    assert_eq!(out["sprint"]["state"], "closed");
    assert_eq!(out["carried_to"]["name"], "Sprint 43");
    assert_eq!(out["issues"][0]["key"], "PROJ-142");
    assert_eq!(out["push"]["results"][0]["ops"][0]["kind"], "move_sprint");
    assert_eq!(out["push"]["results"][0]["ops"][0]["status"], "done");

    let text = ws.read(ISSUE_FILE);
    assert_eq!(out["issues"][0]["changed"], true);
    assert!(text.contains("sprint: Sprint 43"), "{text}");
    assert!(ws
        .read("PROJ-0150. Rotate IdP certificate.md")
        .contains("sprint: Sprint 42"));
}

/// The states a close cannot be asked for, and the sprints it cannot carry into.
#[test]
fn a_sprint_that_cannot_be_closed_says_so_before_sending() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["fetch"]);

    let err = ws.json_err(&["sprint", "close", "Sprint 43"], 2);
    assert!(
        err["message"]
            .as_str()
            .unwrap()
            .contains("has not been started"),
        "{err}"
    );
    let err = ws.json_err(&["sprint", "close", "Sprint 41"], 2);
    assert!(err["message"].as_str().unwrap().contains("already closed"));

    let err = ws.json_err(
        &[
            "sprint",
            "close",
            "Sprint 42",
            "--move-incomplete-to",
            "Sprint 41",
        ],
        2,
    );
    assert!(
        err["message"].as_str().unwrap().contains("is closed"),
        "{err}"
    );

    let err = ws.json_err(
        &[
            "sprint",
            "close",
            "Sprint 42",
            "--move-incomplete-to",
            "Sprint 42",
        ],
        2,
    );
    assert!(err["message"]
        .as_str()
        .unwrap()
        .contains("cannot carry its own issues over to itself"));
}

/// The same escape hatch `create` offers, for the same reason: neither of these
/// can be reviewed with `diff` first.
#[test]
fn start_and_edit_print_the_call_under_a_dry_run() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["fetch"]);

    let out = ws.json(&["sprint", "edit", "43", "--goal", "Ship SSO.", "-n"]);
    assert_eq!(out["dry_run"], true);
    assert_eq!(out["sprint"], Value::Null);
    assert_eq!(out["request"]["body"]["goal"], "Ship SSO.");

    let listed = ws.json(&["sprints", "--board", "12"]);
    let s = listed["sprints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == "43")
        .unwrap()
        .clone();
    assert_eq!(s["goal"], Value::Null);
    assert_eq!(s["state"], "future");
}

/// One key that is not here does not cost the others their move.
#[test]
fn an_issue_the_workspace_does_not_have_is_reported_and_the_rest_still_move() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let out = ws.json(&["sprint", "add", "PROJ-142", "PROJ-999", "--sprint", "43"]);
    let keys: Vec<&str> = out["issues"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["key"].as_str().unwrap())
        .collect();
    assert_eq!(keys, ["PROJ-142"]);
    assert!(
        out["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w.as_str().unwrap().contains("PROJ-999")),
        "{out}"
    );

    let err = ws.json_err(&["sprint", "add", "PROJ-998", "--sprint", "43"], 2);
    assert!(
        err["message"]
            .as_str()
            .unwrap()
            .contains("not in this workspace")
            || err["message"]
                .as_str()
                .unwrap()
                .contains("none of the 1 issue(s) named")
    );
}

/// The safety check `jired diff` exists to be is only useful if it shows the
/// same set of changes the push will act on. Sprint history — the entries
/// before the last — is the server's record, so a file that differs only there
/// is not a difference: `status`, `push` and `diff` all have to agree.
#[test]
fn diff_leaves_out_sprint_history_it_could_never_push() {
    let ws = Ws::new();
    ws.mutate_remote("PROJ-142", |issue| {
        issue["fields"]["customfield_10020"] = serde_json::json!([
            {"id": 41, "name": "Sprint 41", "state": "closed"},
            {"id": 42, "name": "Sprint 42", "state": "active"},
        ]);
    });
    ws.init();
    ws.json(&["pull"]);

    let text = ws
        .read(ISSUE_FILE)
        .replace("sprint:\n- Sprint 41\n- Sprint 42", "sprint: Sprint 42");
    ws.write(ISSUE_FILE, &text);

    let status = ws.json(&["status"]);
    assert_eq!(status["dirty"].as_array().map(std::vec::Vec::len), Some(0));
    let diff = ws.json(&["diff"]);
    assert_eq!(
        diff["issues"].as_array().map(std::vec::Vec::len),
        Some(0),
        "diff must not report what push cannot send: {diff}"
    );

    ws.write(
        ISSUE_FILE,
        &text.replace("summary: Fix login flow", "summary: Fix the login flow"),
    );
    let diff = ws.json(&["diff"]);
    let fields = diff["issues"][0]["fields"].as_array().unwrap();
    let sprint = fields
        .iter()
        .find(|f| f["field"] == "sprint")
        .expect("shown for context");
    assert_eq!(sprint["sendable"], false);
    let summary = fields.iter().find(|f| f["field"] == "summary").unwrap();
    assert_eq!(summary["sendable"], true);
    assert_eq!(diff["stat"]["fields"], 1, "only the sendable field counts");

    let dry = ws.json(&["push", "--dry-run"]);
    let ops = dry["results"][0]["ops"].as_array().unwrap();
    assert_eq!(ops.len(), 1);
    assert_eq!(ops[0]["kind"], "update_fields");
}

/// Three boards over one project's backlog commonly share a sprint pool: every
/// one of them answers with the same sprints, and the sprints name the board
/// that owns them rather than the board that was asked. Making somebody choose
/// between three identical answers is a question not worth asking.
#[test]
fn sprints_needs_no_board_when_every_board_gives_the_same_answer() {
    let ws = Ws::new();
    ws.write_fixture(
        "boards.json",
        &serde_json::json!([
            {"id": "11", "name": "TSK board", "type": "scrum"},
            {"id": "12", "name": "sprints", "type": "scrum"},
            {"id": "13", "name": "TSK", "type": "scrum"},
        ]),
    );
    ws.init();

    let out = ws.json(&["sprints"]);
    let names: Vec<&str> = out["sprints"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"Sprint 42"), "{out}");
}

/// When the boards really do have different sprints there is a choice to make,
/// and the error makes it: it names every value that would work.
#[test]
fn sprints_asks_which_board_when_the_boards_disagree() {
    let ws = Ws::new();
    ws.write_fixture(
        "boards.json",
        &serde_json::json!([
            {"id": "11", "name": "TSK board", "type": "scrum"},
            {"id": "12", "name": "sprints", "type": "scrum"},
        ]),
    );
    ws.write_fixture(
        "sprints-11.json",
        &serde_json::json!([
            {"id": "77", "name": "Ops Sprint 7", "state": "active", "board_id": "11"},
        ]),
    );
    ws.init();

    let err = ws.json_err(&["sprints"], 7);
    assert_eq!(err["kind"], "missing_value");
    let hint = err["hint"].as_str().unwrap_or_default();
    assert!(
        hint.contains("TSK board (11)") && hint.contains("sprints (12)"),
        "{err}"
    );

    let out = ws.json(&["sprints", "--board", "11"]);
    assert_eq!(out["sprints"][0]["name"], "Ops Sprint 7");
}

/// Data Center leaves the project out of the board listing, so a script cannot
/// tell which board belongs to the project it is working in. The board's own
/// configuration knows, and `jired boards` asks it.
#[test]
fn boards_says_which_project_each_board_belongs_to() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.write_fixture(
        "boards.json",
        &serde_json::json!([
            {"id": "11", "name": "TSK board", "type": "scrum"},
            {"id": "13", "name": "TSK", "type": "kanban"},
        ]),
    );
    ws.write_fixture(
        "board-11-config.json",
        &serde_json::json!({"location": {"type": "project", "key": "DC", "name": "Data Centre"}}),
    );
    ws.init();

    let out = ws.json(&["boards"]);
    assert_eq!(out["boards"][0]["project_key"], "DC");
    assert!(out["boards"][1]["project_key"].is_null(), "{out}");
}

/// The `location` in a board's configuration is a Cloud field: Data Center
/// leaves it out of that payload entirely and answers on the board's project
/// listing instead. Reading only the Cloud shape is why every board on a real
/// DC instance came back `project_key: null`, leaving a script no way to pick
/// one — and why the column never appeared on screen either.
#[test]
fn a_data_center_board_is_placed_from_its_project_listing() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.write_fixture(
        "boards.json",
        &serde_json::json!([
            {"id": "11", "name": "TSK board", "type": "scrum"},
            {"id": "12", "name": "sprints", "type": "scrum"},
            {"id": "13", "name": "TSK", "type": "kanban"},
        ]),
    );
    for id in ["11", "12", "13"] {
        ws.write_fixture(
            &format!("board-{id}-config.json"),
            &serde_json::json!({
                "id": id,
                "name": "a board",
                "type": "scrum",
                "filter": {"id": "10100"},
            }),
        );
    }
    for id in ["11", "12"] {
        ws.write_fixture(
            &format!("board-{id}-projects.json"),
            &serde_json::json!({"values": [{"id": "10000", "key": "DC", "name": "Data Centre"}]}),
        );
    }
    // Two projects have no single answer; naming the first would be a guess (ADR-0050).
    ws.write_fixture(
        "board-13-projects.json",
        &serde_json::json!({"values": [{"key": "DC"}, {"key": "OPS"}]}),
    );
    ws.init();

    let out = ws.json(&["boards"]);
    assert_eq!(out["boards"][0]["project_key"], "DC");
    assert_eq!(out["boards"][1]["project_key"], "DC");
    assert!(out["boards"][2]["project_key"].is_null(), "{out}");

    let text = String::from_utf8(ws.cmd(&["boards"]).output().unwrap().stdout).unwrap();
    assert!(text.contains("DC"), "no project column in:\n{text}");
}

/// `sprint create` puts the new sprint in the local cache on the way out, so a
/// `sprint:` naming it resolves on the very next push — no fetch in between.
/// Without that, creating a sprint and using it would need a round trip nobody
/// would think to make.
#[test]
fn a_sprint_just_created_can_be_pushed_into_without_a_fetch() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let created = ws.json(&["sprint", "create", "--board", "12", "Sprint 44"]);
    let id = created["sprint"]["id"].as_str().unwrap().to_string();

    let text = ws
        .read(ISSUE_FILE)
        .replace("sprint: Sprint 42", "sprint: Sprint 44");
    ws.write(ISSUE_FILE, &text);

    let dry = ws.json(&["push", "--dry-run"]);
    let op = &dry["results"][0]["ops"][0];
    assert_eq!(op["kind"], "move_sprint");
    assert_eq!(
        op["request"]["path"],
        format!("/rest/agile/1.0/sprint/{id}/issue")
    );
    assert_eq!(op["summary"], "Sprint 42 → Sprint 44");
    assert!(dry["warnings"].as_array().unwrap().is_empty(), "{dry}");

    let push = ws.json(&["push"]);
    assert_eq!(push["results"][0]["ops"][0]["status"], "done");
}
