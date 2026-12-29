use crate::workspace::{
    journaled, journaled_code, validate_against, with_project_roles, Deployment, Ws, ROLES_FILE,
};
use serde_json::{json, Value};
use std::path::Path;

const SCREEN_SCHEME_FILE: &str = "admin/screens/scheme.toml";

const DEFAULT_SCREEN_FILE: &str = "admin/screens/10100 DC Default Issue Screen.toml";

const BUG_SCREEN_FILE: &str = "admin/screens/10101 DC Bug Create Screen.toml";

const SCREEN_FILE_EXAMPLE: &str = r#"# Screen "DC Default Issue Screen" — written by `jired pull`, sent back by `jired push`.
#
# Its tabs in order, and the fields on each in order. Move a line to move a
# field, delete one to take the field off the screen, add one to put a field
# on it (`jired fields` lists the ids). A new tab is a [[tab]] block with a
# name and no id. A screen can serve other projects: they see every change.
#
# The comments are jired's and are rewritten with the file: yours are not kept.

[screen]
id = "10100"
name = "DC Default Issue Screen"

[[tab]]
id = "10200"
name = "Field Tab"
fields = [
    "summary",  # Summary
    "issuetype",  # Issue Type
    "description",  # Description
    "customfield_10100",  # Story Points
]

[[tab]]
id = "10201"
name = "Details"
fields = []
"#;

const SCREEN_SCHEME_EXAMPLE: &str = r#"# Screens of DC — written by `jired pull`. Read-only: which screen an issue
# type uses for which operation is changed in Jira, not here.
#
# The screens themselves are the files beside this one, and those can be
# edited and pushed.

[scheme]
id = "10300"
name = "DC: Issue Type Screen Scheme"

[[screen-scheme]]
id = "10200"
name = "DC: Default Screen Scheme"
default = true
issue-types = ["Story", "Task"]
create = "10100 DC Default Issue Screen"
edit = "10100 DC Default Issue Screen"
view = "10100 DC Default Issue Screen"

[[screen-scheme]]
id = "10201"
name = "DC: Bug Screen Scheme"
issue-types = ["Bug"]
create = "10101 DC Bug Create Screen"
edit = "10100 DC Default Issue Screen"
view = "10100 DC Default Issue Screen"
"#;

fn with_screens(ws: &Ws) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/screens")
        .join(ws.deployment.dir());
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        std::fs::copy(entry.path(), ws.fixtures.join(entry.file_name())).unwrap();
    }
}

fn screens_ws_of(deployment: Deployment) -> Ws {
    let ws = Ws::of(deployment);
    with_screens(&ws);
    ws.init();
    ws.json(&["config", "add", "admin.sync", "screens"]);
    ws
}

fn screens_ws() -> Ws {
    screens_ws_of(Deployment::DataCenter)
}

/// Change the screens on the "server".
fn mutate_screens(ws: &Ws, f: impl Fn(&mut Value)) {
    let path = ws.fixtures.join("screens.json");
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    f(&mut v);
    std::fs::write(&path, serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// On the server, the Details tab of the default screen gains Labels.
fn server_adds_labels(v: &mut Value) {
    v["screens"][0]["tabs"][1]["fields"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id": "labels", "name": "Labels"}));
}

fn edited_screen(ws: &Ws, file: &str, edit: impl Fn(&str) -> String) {
    ws.json(&["pull"]);
    let text = edit(&ws.read(file));
    ws.write(file, &text);
}

fn screen_calls(calls: &[Value]) -> Vec<&Value> {
    calls
        .iter()
        .filter(|c| c["path"].as_str().unwrap().contains("/screens/"))
        .collect()
}

/// Labels goes on the Field Tab, after Summary.
fn add_labels_after_summary(t: &str) -> String {
    t.replace(
        "    \"summary\",  # Summary\n",
        "    \"summary\",  # Summary\n    \"labels\",\n",
    )
}

#[test]
fn a_project_pull_writes_the_screens() {
    let ws = screens_ws();
    let report = ws.json(&["pull"]);
    assert_eq!(ws.read(SCREEN_SCHEME_FILE), SCREEN_SCHEME_EXAMPLE);
    assert_eq!(ws.read(DEFAULT_SCREEN_FILE), SCREEN_FILE_EXAMPLE);
    let bug = ws.read(BUG_SCREEN_FILE);
    assert!(
        bug.contains("    \"environment\",  # Environment\n"),
        "{bug}"
    );
    let screens = &report["project_screens"];
    assert_eq!(screens["scheme"], "created", "{report:#}");
    assert_eq!(screens["screens"].as_array().unwrap().len(), 2);
    assert_eq!(report["fetched"]["project_screens"]["status"], "refreshed");
    validate_against("pull", &report);
    let fetch = ws.json(&["fetch"]);
    assert_eq!(fetch["project_screens"]["status"], "unchanged", "{fetch:#}");
    validate_against("fetch", &fetch);
}

#[test]
fn screens_are_not_pulled_unless_asked_for() {
    let ws = Ws::of(Deployment::DataCenter);
    with_screens(&ws);
    ws.init();
    let report = ws.json(&["pull"]);
    assert!(report.get("project_screens").is_none(), "{report:#}");
    assert!(!ws.path().join("admin").exists());
}

#[test]
fn an_account_that_may_not_read_screens_pulls_without_them() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["config", "add", "admin.sync", "screens"]);
    let report = ws.json(&["pull"]);
    assert!(report.get("project_screens").is_none(), "{report:#}");
    assert_eq!(
        report["fetched"]["project_screens"]["status"], "unavailable",
        "{report:#}"
    );
    assert!(!ws.path().join("admin").exists());
}

#[test]
fn re_pulling_unchanged_screens_rewrites_nothing() {
    let ws = screens_ws();
    ws.json(&["pull"]);
    let report = ws.json(&["pull"]);
    assert_eq!(
        report["project_screens"]["scheme"], "unchanged",
        "{report:#}"
    );
    assert_eq!(
        report["project_screens"]["screens"],
        json!([]),
        "{report:#}"
    );
}

#[test]
fn a_screen_changed_on_the_server_is_rewritten() {
    let ws = screens_ws();
    ws.json(&["pull"]);
    mutate_screens(&ws, server_adds_labels);
    let report = ws.json(&["pull"]);
    assert_eq!(
        report["project_screens"]["screens"],
        json!([{"file": DEFAULT_SCREEN_FILE, "outcome": "updated"}]),
        "{report:#}"
    );
    assert!(ws
        .read(DEFAULT_SCREEN_FILE)
        .contains("\"labels\",  # Labels"));
}

#[test]
fn a_screen_edited_locally_is_kept() {
    let ws = screens_ws();
    ws.json(&["pull"]);
    let edited = ws
        .read(DEFAULT_SCREEN_FILE)
        .replace("    \"issuetype\",  # Issue Type\n", "");
    ws.write(DEFAULT_SCREEN_FILE, &edited);
    let report = ws.json(&["pull"]);
    assert_eq!(
        report["project_screens"]["screens"],
        json!([]),
        "{report:#}"
    );
    assert_eq!(ws.read(DEFAULT_SCREEN_FILE), edited);
}

#[test]
fn a_screen_both_sides_changed_is_left_unsynced_and_theirs_takes_the_servers() {
    let ws = screens_ws();
    ws.json(&["pull"]);
    let edited = ws
        .read(DEFAULT_SCREEN_FILE)
        .replace("    \"issuetype\",  # Issue Type\n", "");
    ws.write(DEFAULT_SCREEN_FILE, &edited);
    mutate_screens(&ws, server_adds_labels);
    let report = ws.json(&["pull"]);
    assert_eq!(
        report["project_screens"]["screens"][0]["outcome"], "unsynced",
        "{report:#}"
    );
    assert_eq!(ws.read(DEFAULT_SCREEN_FILE), edited);

    let report = ws.json(&["pull", "--strategy", "ours", "--yes"]);
    assert_eq!(
        report["project_screens"]["screens"],
        json!([]),
        "{report:#}"
    );
    assert_eq!(ws.read(DEFAULT_SCREEN_FILE), edited);

    let report = ws.json(&["pull", "--strategy", "theirs", "--yes"]);
    assert_eq!(
        report["project_screens"]["screens"][0]["outcome"], "updated",
        "{report:#}"
    );
    assert!(ws.read(DEFAULT_SCREEN_FILE).contains("\"issuetype\""));
}

#[test]
fn a_screen_renamed_on_the_server_has_its_file_renamed() {
    let ws = screens_ws();
    ws.json(&["pull"]);
    mutate_screens(&ws, |v| v["screens"][1]["name"] = json!("DC Bug Screen"));
    let report = ws.json(&["pull"]);
    let file = "admin/screens/10101 DC Bug Screen.toml";
    assert_eq!(
        report["project_screens"]["screens"],
        json!([{"file": file, "outcome": "updated"}]),
        "{report:#}"
    );
    assert!(ws.path().join(file).exists());
    assert!(!ws.path().join(BUG_SCREEN_FILE).exists());
}

#[test]
fn a_screen_the_project_stopped_using_loses_its_file() {
    let ws = screens_ws();
    ws.json(&["pull"]);
    let stop_using_bug = |v: &mut Value| {
        v["screen_schemes"][1]["create"] = json!("10100");
        v["screens"].as_array_mut().unwrap().remove(1);
    };
    mutate_screens(&ws, stop_using_bug);
    let report = ws.json(&["pull"]);
    assert!(
        report["project_screens"]["screens"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["outcome"] == "deleted"),
        "{report:#}"
    );
    assert!(!ws.path().join(BUG_SCREEN_FILE).exists());
}

#[test]
fn a_screen_the_project_stopped_using_keeps_its_file_when_it_has_edits() {
    let ws = screens_ws();
    ws.json(&["pull"]);
    let edited = ws
        .read(BUG_SCREEN_FILE)
        .replace("    \"environment\",  # Environment\n", "");
    ws.write(BUG_SCREEN_FILE, &edited);
    mutate_screens(&ws, |v| {
        v["screen_schemes"][1]["create"] = json!("10100");
        v["screens"].as_array_mut().unwrap().remove(1);
    });
    let report = ws.json(&["pull"]);
    assert!(ws.path().join(BUG_SCREEN_FILE).exists());
    assert!(
        report["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w.as_str().unwrap().contains("no longer uses")),
        "{report:#}"
    );
}

#[test]
fn an_edited_scheme_file_is_overwritten_with_a_warning() {
    let ws = screens_ws();
    ws.json(&["pull"]);
    ws.write(
        SCREEN_SCHEME_FILE,
        &ws.read(SCREEN_SCHEME_FILE).replace("Story", "Epic"),
    );
    let report = ws.json(&["pull"]);
    assert_eq!(report["project_screens"]["scheme"], "updated", "{report:#}");
    assert_eq!(ws.read(SCREEN_SCHEME_FILE), SCREEN_SCHEME_EXAMPLE);
    assert!(
        report["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w.as_str().unwrap().contains("read-only")),
        "{report:#}"
    );
}

#[test]
fn a_named_pull_and_a_dry_run_write_no_screens() {
    let ws = screens_ws();
    let report = ws.json(&["pull", "DC-77"]);
    assert!(report.get("project_screens").is_none(), "{report:#}");
    let report = ws.json(&["pull", "--dry-run"]);
    assert_eq!(report["project_screens"]["scheme"], "created", "{report:#}");
    assert!(!ws.path().join("admin").exists());
}

#[test]
fn doctor_and_clean_leave_the_screens_alone() {
    let ws = screens_ws();
    ws.json(&["pull"]);
    for args in [&["doctor"][..], &["clean"][..]] {
        let out = ws.cmd(args).arg("--json").output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(!text.contains("admin/"), "{args:?}: {text}");
    }
    assert_eq!(ws.read(DEFAULT_SCREEN_FILE), SCREEN_FILE_EXAMPLE);
}

#[test]
fn the_screens_are_written_on_cloud_too() {
    let ws = screens_ws_of(Deployment::Cloud);
    ws.json(&["pull"]);
    assert!(ws.read(SCREEN_SCHEME_FILE).starts_with("# Screens of PROJ"));
    assert_eq!(ws.read(DEFAULT_SCREEN_FILE), SCREEN_FILE_EXAMPLE);
}

#[test]
fn status_lists_a_screens_local_edits() {
    let ws = screens_ws();
    edited_screen(&ws, DEFAULT_SCREEN_FILE, add_labels_after_summary);
    let status = ws.json(&["status"]);
    let s = &status["project_screens"][0];
    assert_eq!(s["file"], DEFAULT_SCREEN_FILE, "{status:#}");
    assert_eq!(s["state"], "dirty");
    assert_eq!(
        s["changes"],
        json!(["labels on Field Tab", "labels after summary"])
    );
    validate_against("status", &status);
    let out = ws.cmd(&["status"]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("has local edits:"), "{text}");
}

#[test]
fn push_dry_run_shows_the_screen_calls_and_sends_nothing() {
    let ws = screens_ws();
    edited_screen(&ws, DEFAULT_SCREEN_FILE, add_labels_after_summary);
    let (report, calls) = journaled(&ws, &["push", "--dry-run"]);
    assert!(calls.is_empty(), "{calls:?}");
    let ops = report["project_screens"][0]["ops"].as_array().unwrap();
    assert_eq!(ops.len(), 2, "{report:#}");
    assert_eq!(ops[0]["kind"], "add_screen_field");
    assert_eq!(ops[0]["status"], "planned");
    validate_against("push", &report);
}

#[test]
fn push_adds_a_field_where_the_file_puts_it() {
    let ws = screens_ws();
    edited_screen(&ws, DEFAULT_SCREEN_FILE, add_labels_after_summary);
    let (report, calls) = journaled(&ws, &["push"]);
    assert_eq!(report["project_screens"][0]["ok"], true, "{report:#}");
    let sent = screen_calls(&calls);
    assert_eq!(sent.len(), 2, "{calls:?}");
    assert_eq!(sent[0]["method"], "POST");
    assert_eq!(
        sent[0]["path"],
        "/rest/api/2/screens/10100/tabs/10200/fields"
    );
    assert_eq!(sent[0]["body"], json!({"fieldId": "labels"}));
    assert_eq!(
        sent[1]["path"],
        "/rest/api/2/screens/10100/tabs/10200/fields/labels/move"
    );
    assert_eq!(sent[1]["body"], json!({"after": "summary"}));
    validate_against("push", &report);
    assert!(ws
        .read(DEFAULT_SCREEN_FILE)
        .contains("    \"labels\",  # Labels\n"));
    assert!(ws.json(&["status"]).get("project_screens").is_none());
}

#[test]
fn push_moves_a_field_with_one_call() {
    let ws = screens_ws();
    edited_screen(&ws, DEFAULT_SCREEN_FILE, |t| {
        t.replace("    \"description\",  # Description\n", "")
            .replace(
                "fields = [\n    \"summary\"",
                "fields = [\n    \"description\",\n    \"summary\"",
            )
    });
    let (_, calls) = journaled(&ws, &["push"]);
    let sent = screen_calls(&calls);
    assert_eq!(sent.len(), 1, "{calls:?}");
    assert_eq!(sent[0]["body"], json!({"position": "First"}));
    assert!(ws.json(&["status"]).get("project_screens").is_none());
}

#[test]
fn push_moves_a_field_to_another_tab() {
    let ws = screens_ws();
    edited_screen(&ws, DEFAULT_SCREEN_FILE, |t| {
        t.replace("    \"customfield_10100\",  # Story Points\n", "")
            .replace(
                "name = \"Details\"\nfields = []",
                "name = \"Details\"\nfields = [\"customfield_10100\"]",
            )
    });
    let (_, calls) = journaled(&ws, &["push"]);
    let sent = screen_calls(&calls);
    assert_eq!(sent.len(), 2, "{calls:?}");
    assert_eq!(sent[0]["method"], "DELETE");
    assert_eq!(
        sent[0]["path"],
        "/rest/api/2/screens/10100/tabs/10200/fields/customfield_10100"
    );
    assert_eq!(
        sent[1]["path"],
        "/rest/api/2/screens/10100/tabs/10201/fields"
    );
    assert!(ws.json(&["status"]).get("project_screens").is_none());
}

#[test]
fn push_creates_a_tab_and_fills_it() {
    let ws = screens_ws();
    edited_screen(&ws, DEFAULT_SCREEN_FILE, |t| {
        format!("{t}\n[[tab]]\nname = \"Review\"\nfields = [\"customfield_10200\"]\n")
    });
    let report = ws.json(&["push", "--dry-run"]);
    let ops = report["project_screens"][0]["ops"].as_array().unwrap();
    assert_eq!(
        ops[1]["request"]["path"], "/rest/api/2/screens/10100/tabs/{new:Review}/fields",
        "{report:#}"
    );
    let (report, calls) = journaled(&ws, &["push"]);
    assert_eq!(report["project_screens"][0]["ok"], true, "{report:#}");
    assert_eq!(screen_calls(&calls)[0]["body"], json!({"name": "Review"}));
    let text = ws.read(DEFAULT_SCREEN_FILE);
    assert!(
        text.contains("[[tab]]\nid = \"") && text.contains("name = \"Review\""),
        "{text}"
    );
    assert!(
        text.contains("\"customfield_10200\",  # Reviewer"),
        "{text}"
    );
    assert!(ws.json(&["status"]).get("project_screens").is_none());
}

#[test]
fn push_renames_reorders_and_deletes_tabs() {
    let ws = screens_ws();
    edited_screen(&ws, DEFAULT_SCREEN_FILE, |t| {
        let details = "\n[[tab]]\nid = \"10201\"\nname = \"Details\"\nfields = []\n";
        let t = t.replace(details, "");
        t.replace(
            "\n[[tab]]\nid = \"10200\"",
            "\n[[tab]]\nid = \"10201\"\nname = \"Extra\"\nfields = []\n\n[[tab]]\nid = \"10200\"",
        )
    });
    let (_, calls) = journaled(&ws, &["push"]);
    let sent = screen_calls(&calls);
    assert_eq!(sent.len(), 2, "{calls:?}");
    assert_eq!(sent[0]["method"], "PUT");
    assert_eq!(sent[0]["body"], json!({"name": "Extra"}));
    assert_eq!(
        sent[1]["path"],
        "/rest/api/2/screens/10100/tabs/10201/move/0"
    );

    let text = ws.read(DEFAULT_SCREEN_FILE);
    let gone = text.replace(
        "\n[[tab]]\nid = \"10201\"\nname = \"Extra\"\nfields = []\n",
        "",
    );
    ws.write(DEFAULT_SCREEN_FILE, &gone);
    let (_, calls) = journaled(&ws, &["push"]);
    let sent = screen_calls(&calls);
    assert_eq!(
        sent.len(),
        1,
        "a deleted tab needs no move first: {calls:?}"
    );
    assert_eq!(sent[0]["method"], "DELETE");
    assert_eq!(sent[0]["path"], "/rest/api/2/screens/10100/tabs/10201");
    assert!(ws.json(&["status"]).get("project_screens").is_none());
}

#[test]
fn a_field_listed_twice_is_refused() {
    let ws = screens_ws();
    edited_screen(&ws, DEFAULT_SCREEN_FILE, |t| {
        t.replace(
            "name = \"Details\"\nfields = []",
            "name = \"Details\"\nfields = [\"summary\"]",
        )
    });
    let (_, calls) = journaled_code(&ws, &["push"], 2);
    assert!(screen_calls(&calls).is_empty(), "{calls:?}");
}

#[test]
fn a_field_the_screen_cannot_take_is_refused() {
    let ws = screens_ws();
    edited_screen(&ws, DEFAULT_SCREEN_FILE, |t| {
        t.replace(
            "name = \"Details\"\nfields = []",
            "name = \"Details\"\nfields = [\"resolution\"]",
        )
    });
    let (report, calls) = journaled_code(&ws, &["push"], 2);
    assert!(screen_calls(&calls).is_empty(), "{calls:?}");
    assert!(
        report["project_screens"][0]["error"]
            .as_str()
            .unwrap()
            .contains("resolution"),
        "{report:#}"
    );
}

#[test]
fn a_renamed_screen_is_refused_and_says_where_to_rename_it() {
    let ws = screens_ws();
    edited_screen(&ws, DEFAULT_SCREEN_FILE, |t| {
        t.replace(
            "name = \"DC Default Issue Screen\"",
            "name = \"Main Screen\"",
        )
    });
    let (report, _) = journaled_code(&ws, &["push"], 2);
    assert!(
        report["project_screens"][0]["error"]
            .as_str()
            .unwrap()
            .contains("rename"),
        "{report:#}"
    );
}

#[test]
fn a_screen_the_server_changed_is_refused_as_stale() {
    let ws = screens_ws();
    edited_screen(&ws, DEFAULT_SCREEN_FILE, add_labels_after_summary);
    mutate_screens(&ws, |v| {
        let fields = v["screens"][0]["tabs"][0]["fields"].as_array_mut().unwrap();
        fields.retain(|f| f["id"] != "issuetype");
        v["available"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id": "issuetype", "name": "Issue Type"}));
    });
    let (report, calls) = journaled_code(&ws, &["push"], 5);
    assert!(screen_calls(&calls).is_empty(), "{calls:?}");
    assert_eq!(report["project_screens"][0]["error_kind"], "conflict");

    let (report, _) = journaled(&ws, &["push", "--force"]);
    assert_eq!(report["project_screens"][0]["ok"], true, "{report:#}");
    let server: Value =
        serde_json::from_str(&std::fs::read_to_string(ws.fixtures.join("screens.json")).unwrap())
            .unwrap();
    let ids: Vec<&str> = server["screens"][0]["tabs"][0]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        ids,
        [
            "summary",
            "labels",
            "issuetype",
            "description",
            "customfield_10100"
        ]
    );
}

#[test]
fn an_order_the_server_does_not_keep_is_exit_10() {
    let ws = screens_ws();
    edited_screen(&ws, DEFAULT_SCREEN_FILE, add_labels_after_summary);
    ws.write_fixture(
        "ignored.json",
        &json!(["POST /rest/api/2/screens/10100/tabs/10200/fields/labels/move"]),
    );
    let (report, _) = journaled_code(&ws, &["push"], 10);
    assert_eq!(
        report["project_screens"][0]["error_kind"], "unsupported_server",
        "{report:#}"
    );
    assert_eq!(ws.json(&["status"])["project_screens"][0]["state"], "dirty");
}

#[test]
fn a_failed_call_skips_the_rest_and_leaves_the_file_dirty() {
    let ws = screens_ws();
    edited_screen(&ws, DEFAULT_SCREEN_FILE, add_labels_after_summary);
    ws.write_fixture(
        "faults.json",
        &json!({"POST /rest/api/2/screens/10100/tabs/10200/fields":
               {"kind": "generic", "message": "boom"}}),
    );
    let (report, _) = journaled_code(&ws, &["push"], 1);
    let ops = report["project_screens"][0]["ops"].as_array().unwrap();
    assert_eq!(ops[0]["status"], "failed", "{report:#}");
    assert_eq!(ops[1]["status"], "skipped", "{report:#}");
    assert!(ws.read(DEFAULT_SCREEN_FILE).contains("\"labels\""));
    assert_eq!(ws.json(&["status"])["project_screens"][0]["state"], "dirty");

    std::fs::remove_file(ws.fixtures.join("faults.json")).unwrap();
    let (report, _) = journaled(&ws, &["push"]);
    assert_eq!(report["project_screens"][0]["ok"], true, "{report:#}");
}

#[test]
fn naming_a_screen_file_pushes_only_that_screen() {
    let ws = Ws::of(Deployment::DataCenter);
    with_screens(&ws);
    with_project_roles(&ws);
    ws.init();
    ws.json(&["config", "add", "admin.sync", "screens"]);
    ws.json(&["config", "add", "admin.sync", "roles"]);
    edited_screen(&ws, DEFAULT_SCREEN_FILE, add_labels_after_summary);
    let bug = ws
        .read(BUG_SCREEN_FILE)
        .replace("    \"environment\",  # Environment\n", "");
    ws.write(BUG_SCREEN_FILE, &bug);
    let roles = ws
        .read(ROLES_FILE)
        .replace("Users = []", "Users = [\"group:qa\"]");
    ws.write(ROLES_FILE, &roles);
    let issue = ws
        .read(ws.issue_file())
        .replace("See DC-78 for the rollback plan.", "See DC-78 first.");
    ws.write(ws.issue_file(), &issue);

    let (report, calls) = journaled(&ws, &["push", DEFAULT_SCREEN_FILE]);
    assert!(
        report["results"].as_array().unwrap().is_empty(),
        "{report:#}"
    );
    assert!(report.get("project_roles").is_none(), "{report:#}");
    assert_eq!(report["project_screens"].as_array().unwrap().len(), 1);
    assert!(
        calls
            .iter()
            .all(|c| c["path"].as_str().unwrap().contains("/screens/10100/")),
        "{calls:?}"
    );
    let status = ws.json(&["status"]);
    assert_eq!(
        status["project_screens"][0]["file"], BUG_SCREEN_FILE,
        "{status:#}"
    );
    assert_eq!(status["project_roles"]["state"], "dirty");
    assert_eq!(status["dirty"][0]["key"], "DC-77");
}

#[test]
fn naming_the_scheme_file_is_refused_as_read_only() {
    let ws = screens_ws();
    ws.json(&["pull"]);
    let err = ws.json_err(&["push", SCREEN_SCHEME_FILE], 2);
    assert!(
        err["message"].as_str().unwrap().contains("read-only"),
        "{err}"
    );
}

#[test]
fn another_commands_push_never_sends_a_screen() {
    let ws = screens_ws();
    edited_screen(&ws, DEFAULT_SCREEN_FILE, add_labels_after_summary);
    let (_, calls) = journaled(&ws, &["comment", "DC-77", "-m", "on it", "--push"]);
    assert_ne!(calls, [] as [serde_json::Value; 0]);
    assert!(screen_calls(&calls).is_empty(), "{calls:?}");
}
