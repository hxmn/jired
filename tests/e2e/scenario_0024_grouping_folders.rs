use crate::workspace::{Ws, ISSUE_FILE};
use serde_json::{json, Value};
use std::path::Path;

/// Resolve a link of whichever kind this platform produced.
/// The grouping check inside a `jired doctor` report.
fn groups_check(report: &Value) -> &Value {
    report["checks"]
        .as_array()
        .expect("doctor reports a list of checks")
        .iter()
        .find(|c| c["name"] == "groups")
        .expect("a --regroup run includes the groups check")
}

fn resolves_to_issue(link: &Path, key: &str) -> bool {
    match std::fs::read_to_string(link) {
        Ok(text) if text.contains(&format!("key: {key}")) => true,
        Ok(text) => text.contains("link: '") && text.contains(key),
        Err(_) => false,
    }
}

#[test]
fn pull_builds_the_parent_and_sprint_folders() {
    let ws = Ws::new();
    ws.init();
    let report = ws.json(&["pull"]);

    let groups = &report["groups"];
    assert!(groups["links"].as_u64().unwrap() > 0, "{report}");

    let parent = ws
        .path()
        .join("by-parent/PROJ-0142. Fix login flow/PROJ-0143. Add integration test.md");
    assert!(
        std::fs::symlink_metadata(&parent).is_ok(),
        "expected a link at {}",
        parent.display()
    );
    assert!(resolves_to_issue(&parent, "PROJ-143"));

    let sprint = ws
        .path()
        .join("sprints/Sprint 42/PROJ-0142. Fix login flow.md");
    assert!(std::fs::symlink_metadata(&sprint).is_ok());
    assert!(resolves_to_issue(&sprint, "PROJ-142"));
}

#[test]
fn a_closed_sprint_is_skipped_unless_asked_for() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    assert!(!ws.path().join("sprints/Sprint 41").exists());
}

#[test]
fn board_columns_group_issues_by_status() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let in_progress = ws
        .path()
        .join("boards/Platform Board/In Progress/PROJ-0142. Fix login flow.md");
    assert!(
        std::fs::symlink_metadata(&in_progress).is_ok(),
        "expected {}",
        in_progress.display()
    );
    let todo = ws
        .path()
        .join("boards/Platform Board/To Do/PROJ-0150. Rotate IdP certificate.md");
    assert!(std::fs::symlink_metadata(&todo).is_ok());
}

#[test]
fn grouping_folders_are_never_mistaken_for_issues() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let status = ws.json(&["status"]);
    assert_eq!(status["workspace"]["issues"], 3);
    assert_eq!(status["dirty"], json!([]));

    let again = ws.json(&["pull"]);
    assert_eq!(again["updated"].as_array().unwrap().len(), 0);
    assert_eq!(again["unchanged"], 3);
    assert_eq!(again["state"]["clean"], true, "{again}");
    let text = ws.cmd(&["pull"]).output().unwrap();
    let text = String::from_utf8_lossy(&text.stdout);
    assert!(
        text.trim_end().ends_with("nothing to push, no conflicts"),
        "{text}"
    );
}

#[test]
fn doctor_regroup_rebuilds_everything_from_the_database() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let sprint = ws
        .path()
        .join("sprints/Sprint 42/PROJ-0142. Fix login flow.md");
    assert!(std::fs::symlink_metadata(&sprint).is_ok());

    for root in ["by-parent", "sprints", "boards"] {
        std::fs::remove_dir_all(ws.path().join(root)).unwrap();
    }
    assert!(!ws.path().join("sprints").exists());

    let report = ws.json(&["doctor", "--regroup"]);
    assert!(
        groups_check(&report)["regrouped"]["links"]
            .as_u64()
            .unwrap()
            > 0
    );
    assert!(
        std::fs::symlink_metadata(&sprint).is_ok(),
        "regroup must restore the link"
    );
    assert!(resolves_to_issue(&sprint, "PROJ-142"));
}

#[test]
fn regroup_clears_a_stale_group_rather_than_leaving_it() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let stale = ws.path().join("sprints/Sprint 40");
    std::fs::create_dir_all(&stale).unwrap();
    // A hard link is left holding this copy once its issue file is rewritten (ADR-0051).
    std::fs::write(
        stale.join("PROJ-0142. Fix login flow.md"),
        ws.read(ISSUE_FILE),
    )
    .unwrap();

    ws.json(&["doctor", "--regroup"]);
    assert!(
        !stale.exists(),
        "a group nothing belongs to must not survive a rebuild"
    );
    assert!(ws
        .path()
        .join("sprints/Sprint 42/PROJ-0142. Fix login flow.md")
        .exists());
}

/// A grouping folder is jired's view, but what someone else put in it is
/// not jired's to delete: a `sprints/` of one's own notes went with every
/// regroup, and so did an edit an editor saved over a link.
#[test]
fn regroup_leaves_what_jired_did_not_make() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let notes = ws.path().join("sprints/retro notes.txt");
    std::fs::write(&notes, "keep me").unwrap();
    let link = ws
        .path()
        .join("sprints/Sprint 42/PROJ-0142. Fix login flow.md");
    let edited = ws
        .read(ISSUE_FILE)
        .replace("priority: High", "priority: Low");
    std::fs::remove_file(&link).unwrap();
    std::fs::write(&link, &edited).unwrap();

    let report = ws.json(&["doctor", "--regroup"]);
    assert_eq!(std::fs::read_to_string(&notes).unwrap(), "keep me");
    assert_eq!(std::fs::read_to_string(&link).unwrap(), edited);
    let text = report.to_string();
    assert!(text.contains("retro notes.txt"), "{report}");
    assert!(text.contains("not a link jired made"), "{report}");
}

#[test]
fn stub_mode_produces_followable_files_where_links_are_unavailable() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    ws.json(&["config", "set", "links.mode", "stub"]);

    let report = ws.json(&["doctor", "--regroup"]);
    assert_eq!(groups_check(&report)["regrouped"]["kind"], "stub");

    let stub = ws
        .path()
        .join("sprints/Sprint 42/PROJ-0142. Fix login flow.md");
    let text = std::fs::read_to_string(&stub).unwrap();
    assert!(text.starts_with("---\nlink: '"), "{text}");
    assert!(
        text.contains("../../PROJ-0142. Fix login flow.md"),
        "{text}"
    );
    assert!(text.contains("[Open the issue]"), "{text}");
}

#[test]
fn dragging_a_card_between_columns_stages_a_transition() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let from = ws
        .path()
        .join("boards/Platform Board/In Progress/PROJ-0142. Fix login flow.md");
    let to_dir = ws.path().join("boards/Platform Board/Done");
    std::fs::create_dir_all(&to_dir).unwrap();
    std::fs::rename(&from, to_dir.join("PROJ-0142. Fix login flow.md")).unwrap();

    let status = ws.json(&["status"]);
    let staged = &status["staged_transitions"][0];
    assert_eq!(staged["key"], "PROJ-142");
    assert_eq!(staged["from"], "In Progress");
    assert_eq!(staged["to"], "Done");
    assert_eq!(staged["origin"], "board-move");

    let diff = ws.json(&["diff"]);
    let row = &diff["issues"][0]["fields"][0];
    assert_eq!(diff["issues"][0]["key"], "PROJ-142", "{diff}");
    assert_eq!(row["field"], "status");
    assert_eq!(row["from"], "In Progress");
    assert_eq!(row["to"], "Done");
    assert_eq!(row["origin"], "board-move");
    let text = ws.cmd(&["status"]).output().unwrap();
    let text = String::from_utf8_lossy(&text.stdout);
    assert!(text.contains("move the link back"), "{text}");

    let dry = ws.json(&["push", "--dry-run"]);
    let op = dry["results"][0]["ops"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["kind"] == "transition")
        .expect("the move was planned");
    assert_eq!(op["request"]["body"]["to"], "Done");

    let push = ws.json(&["push"]);
    assert!(push["results"][0]["ops"]
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["kind"] == "transition" && o["status"] == "done"));

    let after = ws.read(ISSUE_FILE);
    assert!(after.contains("status: Done"), "{after}");
    assert_eq!(ws.json(&["status"])["staged_transitions"], json!([]));
}

#[test]
fn a_card_left_where_it_belongs_stages_nothing() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let status = ws.json(&["status"]);
    assert!(
        status["staged_transitions"].as_array().unwrap().is_empty(),
        "{status}"
    );
}

/// Jira names every board of a project after it — `DELTA board` for the Scrum
/// one and the Kanban one — and the two shared a folder, so each judged the
/// other's cards: a fresh pull reported `To Do → To Do` for every card the
/// second board maps elsewhere.
#[test]
fn two_boards_with_one_name_stage_nothing_after_a_pull() {
    let ws = Ws::new();
    std::fs::write(
        ws.fixtures.join("boards.json"),
        r#"[
          { "id": "12", "name": "Platform Board", "type": "scrum", "project_key": "PROJ" },
          { "id": "13", "name": "Platform Board", "type": "kanban", "project_key": "PROJ" }
        ]"#,
    )
    .unwrap();
    std::fs::write(
        ws.fixtures.join("board-13-columns.json"),
        r#"[
          { "name": "To Do", "status_ids": ["10000"] },
          { "name": "In Progress", "status_ids": ["3"] },
          { "name": "Done", "status_ids": ["5"] }
        ]"#,
    )
    .unwrap();
    ws.init();
    ws.json(&["pull"]);

    let status = ws.json(&["status"]);
    assert!(
        status["staged_transitions"].as_array().unwrap().is_empty(),
        "{status}"
    );
    assert!(
        !ws.json(&["push", "--dry-run"])["results"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["ops"]
                .as_array()
                .unwrap()
                .iter()
                .any(|o| o["kind"] == "transition")),
        "push must not plan a transition nobody asked for"
    );
    let todo = "To Do/PROJ-0150. Rotate IdP certificate.md";
    assert!(
        std::fs::symlink_metadata(ws.path().join("boards/Platform Board (12)").join(todo)).is_ok()
    );
    assert!(
        std::fs::symlink_metadata(ws.path().join("boards/Platform Board (13)").join(todo)).is_err()
    );
}

/// A link in the column named after the issue's own status is where the user
/// expects it, whatever the column's status mapping says: staging a transition
/// from a status to itself only asks Jira for one the workflow does not offer.
#[test]
fn a_card_in_the_column_named_after_its_status_stages_nothing() {
    let ws = Ws::new();
    std::fs::write(
        ws.fixtures.join("board-12-columns.json"),
        r#"[
          { "name": "To Do", "status_ids": ["10000"] },
          { "name": "In Progress", "status_ids": ["1", "3"] },
          { "name": "Done", "status_ids": ["5"] }
        ]"#,
    )
    .unwrap();
    ws.init();
    ws.json(&["pull"]);

    let name = "PROJ-0150. Rotate IdP certificate.md";
    let from = ws
        .path()
        .join("boards/Platform Board/In Progress")
        .join(name);
    let to_dir = ws.path().join("boards/Platform Board/To Do");
    std::fs::create_dir_all(&to_dir).unwrap();
    std::fs::rename(&from, to_dir.join(name)).unwrap();

    let status = ws.json(&["status"]);
    assert!(
        status["staged_transitions"].as_array().unwrap().is_empty(),
        "{status}"
    );
}

#[test]
fn an_explicit_status_edit_wins_over_a_board_move() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let text = ws
        .read(ISSUE_FILE)
        .replace("status: In Progress", "status: Done");
    ws.write(ISSUE_FILE, &text);

    let from = ws
        .path()
        .join("boards/Platform Board/In Progress/PROJ-0142. Fix login flow.md");
    let to_dir = ws.path().join("boards/Platform Board/To Do");
    std::fs::rename(&from, to_dir.join("PROJ-0142. Fix login flow.md")).unwrap();

    let dry = ws.json(&["push", "--dry-run"]);
    let op = dry["results"][0]["ops"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["kind"] == "transition")
        .expect("a transition was planned");
    assert_eq!(op["request"]["body"]["to"], "Done");
}

#[test]
fn a_card_dropped_somewhere_that_is_not_a_column_says_so() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let from = ws
        .path()
        .join("boards/Platform Board/In Progress/PROJ-0142. Fix login flow.md");
    let to_dir = ws.path().join("boards/Platform Board/In Review");
    std::fs::create_dir_all(&to_dir).unwrap();
    std::fs::rename(&from, to_dir.join("PROJ-0142. Fix login flow.md")).unwrap();

    let status = ws.json(&["status"]);
    assert_eq!(status["staged_transitions"], json!([]));
    let warning = status["warnings"][0]["message"]
        .as_str()
        .unwrap_or_default();
    assert!(warning.contains("PROJ-142"), "{status}");
    assert!(warning.contains("not a column"), "{warning}");
}

/// Grouping folders are views over base, and a push moves base. The sprint
/// somebody just made is the one they want to look at, and it has to be there
/// as soon as the push that filled it returns — a pull that writes no file
/// used to leave the folder tree describing where the issue used to be.
#[test]
fn a_push_that_moves_an_issue_rebuilds_the_folder_it_moved_into() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let created = ws.json(&["sprint", "create", "--board", "12", "Sprint 44"]);
    assert_eq!(created["sprint"]["state"], "future");

    let text = ws
        .read(ISSUE_FILE)
        .replace("sprint: Sprint 42", "sprint: Sprint 44");
    ws.write(ISSUE_FILE, &text);
    let push = ws.json(&["push"]);
    assert_eq!(push["results"][0]["ops"][0]["kind"], "move_sprint");
    assert!(
        push["groups"].is_object(),
        "the push rebuilt the folders: {push}"
    );

    assert!(
        ws.path()
            .join("sprints/Sprint 44")
            .join(ISSUE_FILE)
            .exists(),
        "a future sprint is a folder like any other, and the push filled it"
    );
    assert!(
        !ws.path().join("sprints/Sprint 42").exists(),
        "and the sprint it left no longer claims it"
    );
}

/// A push that only says something about an issue leaves the folder tree alone,
/// so a card dragged between board columns and not yet pushed survives it.
#[test]
fn a_push_that_moves_nothing_leaves_the_folders_alone() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let text = ws
        .read(ISSUE_FILE)
        .replace("## Comments", "## Comments\n\n### [new]\n\nOn it.\n");
    ws.write(ISSUE_FILE, &text);
    let push = ws.json(&["push"]);
    assert_eq!(push["results"][0]["ops"][0]["kind"], "create_comment");
    assert!(
        push["groups"].is_null(),
        "nothing moved, nothing rebuilt: {push}"
    );
}
