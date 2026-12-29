use crate::workspace::{
    edited_scheme, grant_and_revoke, journaled, journaled_code, scheme_calls, validate_against,
    with_permission_scheme, with_project_roles, Deployment, Ws, ROLES_FILE, SCHEME_FILE,
};
use serde_json::{json, Value};

fn project_roles_ws() -> Ws {
    let ws = Ws::of(Deployment::DataCenter);
    with_project_roles(&ws);
    ws.init();
    ws
}

/// The "server's" roles, as they stand after the commands of a test.
fn roles_on_server(ws: &Ws) -> Vec<Value> {
    serde_json::from_str::<Value>(
        &std::fs::read_to_string(ws.fixtures.join("project-roles.json")).unwrap(),
    )
    .unwrap()
    .as_array()
    .unwrap()
    .clone()
}

/// The file, exactly as the milestone plan shows it.
const ROLES_EXAMPLE: &str = r#"# Project roles of DC — written by `jired pull`, sent back by `jired push`.
#
# Each role lists who holds it in this project. Add a member to give them the
# role, remove one to take it away, and `ROLE = []` leaves it to nobody;
# `jired push admin/roles.toml --dry-run` shows the calls first.
#
# Members: group:NAME, user:USERNAME (an account id on Cloud). The comments
# here are jired's and are rewritten with the file: yours are not kept.

[roles]
Administrators = [
    "group:jira-administrators",
    "user:ilya",  # Ilya A
]

Developers = [
    "group:dc-ops",
    "user:jane",  # Jane D
]

"Service Desk Team" = []

Users = []
"#;

/// A Data Center workspace with the roles recorded and `admin.sync` naming
/// them — in the workspace's config file, as a user's setting would be: the
/// harness gives every command a fixed environment, so a variable set here
/// would not reach the next one.
fn roles_ws_of(deployment: Deployment) -> Ws {
    let ws = Ws::of(deployment);
    with_project_roles(&ws);
    ws.init();
    ws.json(&["config", "add", "admin.sync", "roles"]);
    ws
}

fn roles_ws() -> Ws {
    roles_ws_of(Deployment::DataCenter)
}

/// Change the members of one role on the "server".
fn mutate_role(ws: &Ws, role: &str, f: impl Fn(&mut Vec<Value>)) {
    let path = ws.fixtures.join("project-roles.json");
    let mut roles: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let r = roles
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|r| r["name"] == role)
        .unwrap();
    f(r["actors"].as_array_mut().unwrap());
    std::fs::write(&path, serde_json::to_string_pretty(&roles).unwrap()).unwrap();
}

fn edited_roles(ws: &Ws, edit: impl Fn(&str) -> String) {
    ws.json(&["pull"]);
    let text = edit(&ws.read(ROLES_FILE));
    ws.write(ROLES_FILE, &text);
}

/// Ilya joins the Developers; Jane leaves them.
fn add_and_remove(text: &str) -> String {
    text.replace(
        "Developers = [\n    \"group:dc-ops\",\n    \"user:jane\",  # Jane D\n]",
        "Developers = [\n    \"group:dc-ops\",\n    \"user:ilya\",\n]",
    )
}

fn role_calls(calls: &[Value]) -> Vec<&Value> {
    calls
        .iter()
        .filter(|c| c["path"].as_str().unwrap().contains("/role/"))
        .collect()
}

/// A Data Center workspace with both the permission scheme and the roles.
fn scheme_and_roles_ws() -> Ws {
    let ws = Ws::of(Deployment::DataCenter);
    with_permission_scheme(&ws);
    with_project_roles(&ws);
    ws.init();
    ws.json(&["config", "add", "admin.sync", "roles"]);
    ws
}

#[test]
fn roles_lists_every_role() {
    let ws = project_roles_ws();
    let doc = ws.json(&["roles"]);
    let names: Vec<&str> = doc["roles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        ["Administrators", "Developers", "Service Desk Team", "Users"]
    );
    assert_eq!(doc["roles"][1]["id"], "10001");
    validate_against("roles", &doc);
}

#[test]
fn role_create_makes_the_role() {
    let ws = project_roles_ws();
    let (doc, calls) = journaled(&ws, &["role", "create", "QA"]);
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(calls[0]["method"], "POST");
    assert_eq!(calls[0]["path"], "/rest/api/2/role");
    assert_eq!(calls[0]["body"], json!({"name": "QA"}));
    assert_eq!(doc["role"]["name"], "QA");
    validate_against("role-create", &doc);
    assert!(roles_on_server(&ws).iter().any(|r| r["name"] == "QA"));

    let dry = ws.json(&[
        "role",
        "create",
        "Triage",
        "--description",
        "First look",
        "-n",
    ]);
    assert_eq!(dry["role"], Value::Null);
    validate_against("role-create", &dry);
}

#[test]
fn role_create_refuses_a_name_that_exists() {
    let ws = project_roles_ws();
    let (_, calls) = journaled_code(&ws, &["role", "create", "developers"], 2);
    assert!(calls.is_empty(), "{calls:?}");
}

#[test]
fn role_edit_sends_only_what_changed() {
    let ws = project_roles_ws();
    let (doc, calls) = journaled(
        &ws,
        &[
            "role",
            "edit",
            "Developers",
            "--name",
            "Engineers",
            "--description",
            "A project role that represents developers in a project",
        ],
    );
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(calls[0]["path"], "/rest/api/2/role/10001");
    assert_eq!(calls[0]["body"], json!({"name": "Engineers"}));
    assert_eq!(doc["role"]["name"], "Engineers");
    validate_against("role-update", &doc);

    let (doc, calls) = journaled(&ws, &["role", "edit", "10001", "--name", "Engineers"]);
    assert!(calls.is_empty(), "{calls:?}");
    assert_eq!(doc["done"], false);
}

#[test]
fn role_delete_asks_first() {
    let ws = project_roles_ws();
    let (_, calls) = journaled_code(&ws, &["role", "delete", "Service Desk Team"], 7);
    assert!(calls.is_empty(), "{calls:?}");
    let (doc, calls) = journaled(&ws, &["role", "delete", "service desk team", "--yes"]);
    assert_eq!(calls[0]["method"], "DELETE");
    assert!(
        calls[0]["path"].as_str().unwrap().ends_with("/role/10003"),
        "{calls:?}"
    );
    validate_against("role-delete", &doc);
    assert!(!roles_on_server(&ws).iter().any(|r| r["id"] == 10003));
}

#[test]
fn role_delete_with_swap_sends_the_other_roles_id() {
    let ws = project_roles_ws();
    let (_, calls) = journaled(
        &ws,
        &[
            "role",
            "delete",
            "Service Desk Team",
            "--swap",
            "Users",
            "--yes",
        ],
    );
    assert_eq!(calls[0]["path"], "/rest/api/2/role/10003?swap=10000");
    let (_, calls) = journaled_code(&ws, &["role", "delete", "Users", "--swap", "users"], 2);
    assert!(calls.is_empty(), "{calls:?}");
}

#[test]
fn an_account_that_may_not_read_roles_is_exit_3() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    let err = ws.json_err(&["roles"], 3);
    assert_eq!(err["kind"], "auth", "{err}");
}

#[test]
fn a_project_pull_writes_the_role_members() {
    let ws = roles_ws();
    let report = ws.json(&["pull"]);
    assert_eq!(ws.read(ROLES_FILE), ROLES_EXAMPLE);
    assert_eq!(report["project_roles"]["outcome"], "created", "{report:#}");
    assert_eq!(report["project_roles"]["file"], ROLES_FILE);
    assert_eq!(report["fetched"]["project_roles"]["status"], "refreshed");
    validate_against("pull", &report);
    let fetch = ws.json(&["fetch"]);
    assert_eq!(fetch["project_roles"]["status"], "unchanged", "{fetch:#}");
    validate_against("fetch", &fetch);

    let out = ws.cmd(&["pull"]).output().unwrap();
    assert!(out.status.success());
}

#[test]
fn roles_are_not_pulled_unless_asked_for() {
    let ws = project_roles_ws();
    let report = ws.json(&["pull"]);
    assert!(report.get("project_roles").is_none(), "{report:#}");
    assert!(
        report["fetched"].get("project_roles").is_none(),
        "{report:#}"
    );
    assert!(!ws.path().join("admin").exists());
}

#[test]
fn an_account_that_may_not_read_roles_pulls_without_them() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["config", "add", "admin.sync", "roles"]);
    let report = ws.json(&["pull"]);
    assert!(!ws.path().join(ROLES_FILE).exists());
    assert!(report.get("project_roles").is_none(), "{report:#}");
    assert_eq!(
        report["fetched"]["project_roles"]["status"], "unavailable",
        "{report:#}"
    );
}

#[test]
fn re_pulling_unchanged_roles_does_not_rewrite_the_file() {
    let ws = roles_ws();
    ws.json(&["pull"]);
    let mine = format!("# my own note\n{}", ws.read(ROLES_FILE));
    ws.write(ROLES_FILE, &mine);
    let report = ws.json(&["pull"]);
    assert_eq!(
        report["project_roles"]["outcome"], "unchanged",
        "{report:#}"
    );
    assert_eq!(ws.read(ROLES_FILE), mine);
}

#[test]
fn a_member_added_on_the_server_merges_into_an_edited_file() {
    let ws = roles_ws();
    ws.json(&["pull"]);
    let edited = ws
        .read(ROLES_FILE)
        .replace("Users = []", "Users = [\"group:qa\"]");
    ws.write(ROLES_FILE, &edited);
    mutate_role(&ws, "Developers", |actors| {
        actors.push(json!({"id": 10400, "displayName": "qa",
                           "type": "atlassian-group-role-actor", "name": "qa"}));
    });
    let report = ws.json(&["pull"]);
    let roles = &report["project_roles"];
    assert_eq!(roles["outcome"], "updated", "{report:#}");
    assert_eq!(
        roles["added"],
        json!([{"role": "Developers", "member": "group:qa"}])
    );
    assert_eq!(roles["local_edits"], 1);
    let text = ws.read(ROLES_FILE);
    assert!(text.contains("Users = [\n    \"group:qa\",\n]"), "{text}");
    assert!(
        text.contains("Developers = [\n    \"group:dc-ops\",\n    \"group:qa\","),
        "{text}"
    );
    let out = ws.cmd(&["pull"]).output().unwrap();
    assert!(out.status.success());
}

#[test]
fn a_member_removed_on_the_server_leaves_the_file_too() {
    let ws = roles_ws();
    ws.json(&["pull"]);
    mutate_role(&ws, "Developers", std::vec::Vec::clear);
    let report = ws.json(&["pull"]);
    let roles = &report["project_roles"];
    assert_eq!(roles["outcome"], "updated", "{report:#}");
    assert_eq!(roles["removed"].as_array().unwrap().len(), 2, "{report:#}");
    assert!(ws.read(ROLES_FILE).contains("Developers = []\n"));

    let out = ws.cmd(&["pull"]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(!text.contains("admin/roles.toml"), "nothing new: {text}");
}

#[test]
fn a_named_pull_leaves_the_roles_alone() {
    let ws = roles_ws();
    let report = ws.json(&["pull", "DC-77"]);
    assert!(!ws.path().join(ROLES_FILE).exists());
    assert!(report.get("project_roles").is_none(), "{report:#}");
}

#[test]
fn a_dry_run_pull_writes_no_roles_file() {
    let ws = roles_ws();
    let report = ws.json(&["pull", "--dry-run"]);
    assert_eq!(report["project_roles"]["outcome"], "created", "{report:#}");
    assert!(!ws.path().join("admin").exists());
}

#[test]
fn strategy_theirs_discards_the_roles_local_edits() {
    let ws = roles_ws();
    ws.json(&["pull"]);
    let edited = ws
        .read(ROLES_FILE)
        .replace("    \"user:jane\",  # Jane D\n", "");
    ws.write(ROLES_FILE, &edited);
    let report = ws.json(&["pull", "--strategy", "theirs", "--yes"]);
    assert_eq!(report["project_roles"]["outcome"], "updated", "{report:#}");
    assert_eq!(ws.read(ROLES_FILE), ROLES_EXAMPLE);
}

#[test]
fn a_roles_file_with_no_synced_copy_is_left_alone() {
    let ws = roles_ws();
    ws.json(&["pull"]);
    let edited = ws
        .read(ROLES_FILE)
        .replace("    \"user:jane\",  # Jane D\n", "");
    ws.write(ROLES_FILE, &edited);
    std::fs::remove_file(ws.path().join(".jired/state.db")).unwrap();
    let report = ws.json(&["pull"]);
    assert_eq!(report["project_roles"]["outcome"], "unsynced", "{report:#}");
    assert!(
        report["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w.as_str().unwrap().contains("no synced copy")),
        "{report:#}"
    );
    assert_eq!(ws.read(ROLES_FILE), edited);
}

#[test]
fn the_roles_are_written_on_cloud_too() {
    let ws = roles_ws_of(Deployment::Cloud);
    ws.json(&["pull"]);
    let text = ws.read(ROLES_FILE);
    assert!(text.starts_with("# Project roles of PROJ"), "{text}");
    assert!(
        text.contains("    \"user:5b1af9jane\",  # Jane D\n"),
        "{text}"
    );
    assert!(text.contains("    \"group:dc-ops\",\n"), "{text}");
}

#[test]
fn doctor_and_clean_leave_the_admin_folder_alone() {
    let ws = roles_ws();
    ws.json(&["pull"]);
    for args in [&["doctor"][..], &["clean"][..]] {
        let out = ws.cmd(args).arg("--json").output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(!text.contains("admin/"), "{args:?}: {text}");
        assert!(!text.contains("roles.toml"), "{args:?}: {text}");
    }
    assert_eq!(ws.read(ROLES_FILE), ROLES_EXAMPLE);
}

#[test]
fn config_add_refuses_an_admin_file_jired_does_not_know() {
    let ws = project_roles_ws();
    let err = ws.json_err(&["config", "add", "admin.sync", "workflows"], 2);
    assert!(
        err["message"].as_str().unwrap().contains("workflows"),
        "{err}"
    );
}

#[test]
fn status_lists_the_roles_local_edits() {
    let ws = roles_ws();
    ws.json(&["pull"]);
    let status = ws.json(&["status"]);
    assert!(status.get("project_roles").is_none(), "{status:#}");

    let edited = ws
        .read(ROLES_FILE)
        .replace("    \"user:jane\",  # Jane D\n", "")
        .replace("Users = []", "Users = [\"group:qa\"]");
    ws.write(ROLES_FILE, &edited);
    let status = ws.json(&["status"]);
    let roles = &status["project_roles"];
    assert_eq!(roles["state"], "dirty", "{status:#}");
    assert_eq!(
        roles["added"],
        json!([{"role": "Users", "member": "group:qa"}])
    );
    assert_eq!(
        roles["removed"],
        json!([{"role": "Developers", "member": "user:jane"}])
    );
    assert!(status["dirty"].as_array().unwrap().is_empty(), "{status:#}");
    validate_against("status", &status);

    let out = ws.cmd(&["status"]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("admin/roles.toml has local edits:"), "{text}");
    assert!(text.contains("+ Users       group:qa"), "{text}");
}

#[test]
fn status_names_a_role_that_does_not_exist() {
    let ws = roles_ws();
    ws.json(&["pull"]);
    let edited = format!("{}\nQA = [\"user:jane\"]\n", ws.read(ROLES_FILE));
    ws.write(ROLES_FILE, &edited);
    let status = ws.json(&["status"]);
    let roles = &status["project_roles"];
    assert_eq!(roles["state"], "invalid", "{status:#}");
    assert!(
        roles["problems"][0]
            .as_str()
            .unwrap()
            .contains("jired role create QA"),
        "{status:#}"
    );
}

#[test]
fn push_dry_run_shows_the_member_calls_and_sends_nothing() {
    let ws = roles_ws();
    edited_roles(&ws, add_and_remove);
    let (report, calls) = journaled(&ws, &["push", "--dry-run"]);
    assert!(calls.is_empty(), "{calls:?}");
    let roles = &report["project_roles"];
    assert_eq!(roles["key"], ROLES_FILE, "{report:#}");
    let ops = roles["ops"].as_array().unwrap();
    assert_eq!(ops.len(), 2, "{report:#}");
    assert_eq!(ops[0]["kind"], "add_role_member");
    assert_eq!(ops[0]["status"], "planned");
    assert_eq!(ops[0]["summary"], "Developers: user:ilya");
    assert_eq!(ops[1]["kind"], "remove_role_member");
    validate_against("push", &report);
    assert_eq!(ws.json(&["status"])["project_roles"]["state"], "dirty");
}

#[test]
fn push_adds_then_removes_and_leaves_the_roles_clean() {
    let ws = roles_ws();
    edited_roles(&ws, add_and_remove);
    let (report, calls) = journaled(&ws, &["push"]);
    assert_eq!(report["project_roles"]["ok"], true, "{report:#}");
    let sent = role_calls(&calls);
    assert_eq!(sent.len(), 2, "{calls:?}");
    assert_eq!(sent[0]["method"], "POST");
    assert_eq!(sent[0]["path"], "/rest/api/2/project/DC/role/10001");
    assert_eq!(sent[0]["body"], json!({"user": ["ilya"]}));
    assert_eq!(sent[1]["method"], "DELETE");
    assert_eq!(
        sent[1]["path"],
        "/rest/api/2/project/DC/role/10001?user=jane"
    );
    validate_against("push", &report);
    assert!(ws.json(&["status"]).get("project_roles").is_none());
    let text = ws.read(ROLES_FILE);
    assert!(text.contains("    \"user:ilya\",  # Ilya A\n"), "{text}");

    let out = ws.cmd(&["push"]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("nothing to push"), "{text}");
}

#[test]
fn a_group_member_goes_out_as_a_group() {
    let ws = roles_ws();
    edited_roles(&ws, |t| t.replace("Users = []", "Users = [\"group:qa\"]"));
    let (_, calls) = journaled(&ws, &["push"]);
    let sent = role_calls(&calls);
    assert_eq!(sent[0]["path"], "/rest/api/2/project/DC/role/10000");
    assert_eq!(sent[0]["body"], json!({"group": ["qa"]}));
}

#[test]
fn a_user_that_does_not_exist_is_refused_before_anything_is_sent() {
    let ws = roles_ws();
    edited_roles(&ws, |t| {
        t.replace("Users = []", "Users = [\"user:nobody\"]")
    });
    let (report, calls) = journaled_code(&ws, &["push"], 2);
    assert!(role_calls(&calls).is_empty(), "{calls:?}");
    assert!(
        report["project_roles"]["error"]
            .as_str()
            .unwrap()
            .contains("no user `nobody`"),
        "{report:#}"
    );
}

#[test]
fn a_role_the_project_does_not_have_is_refused() {
    let ws = roles_ws();
    edited_roles(&ws, |t| format!("{t}\nQA = [\"user:jane\"]\n"));
    let (report, calls) = journaled_code(&ws, &["push"], 2);
    assert!(role_calls(&calls).is_empty(), "{calls:?}");
    assert!(
        report["project_roles"]["error"]
            .as_str()
            .unwrap()
            .contains("jired role create QA"),
        "{report:#}"
    );
}

#[test]
fn a_deleted_role_line_is_not_read_as_remove_everyone() {
    let ws = roles_ws();
    edited_roles(&ws, |t| {
        t.replace(
            "Developers = [\n    \"group:dc-ops\",\n    \"user:jane\",  # Jane D\n]\n\n",
            "",
        )
    });
    let (_, calls) = journaled_code(&ws, &["push"], 2);
    assert!(role_calls(&calls).is_empty(), "{calls:?}");
}

#[test]
fn roles_the_server_changed_are_refused_as_stale() {
    let ws = roles_ws();
    edited_roles(&ws, add_and_remove);
    mutate_role(&ws, "Users", |actors| {
        actors.push(json!({"id": 10500, "displayName": "qa",
                           "type": "atlassian-group-role-actor", "name": "qa"}));
    });
    let (report, calls) = journaled_code(&ws, &["push"], 5);
    assert!(role_calls(&calls).is_empty(), "{calls:?}");
    assert_eq!(
        report["project_roles"]["error_kind"], "conflict",
        "{report:#}"
    );

    let (report, calls) = journaled(&ws, &["push", "--force"]);
    assert_eq!(report["project_roles"]["ok"], true, "{report:#}");
    assert_eq!(role_calls(&calls).len(), 2, "{calls:?}");
    let text = ws.read(ROLES_FILE);
    assert!(text.contains("Users = [\n    \"group:qa\",\n]"), "{text}");
    assert!(ws.json(&["status"]).get("project_roles").is_none());
}

#[test]
fn a_member_the_server_accepts_and_ignores_is_exit_10() {
    let ws = roles_ws();
    edited_roles(&ws, |t| t.replace("Users = []", "Users = [\"group:qa\"]"));
    ws.write_fixture(
        "ignored.json",
        &json!(["POST /rest/api/2/project/DC/role/10000"]),
    );
    let (report, _) = journaled_code(&ws, &["push"], 10);
    let roles = &report["project_roles"];
    assert_eq!(roles["ops"][0]["status"], "failed", "{report:#}");
    assert_eq!(roles["error_kind"], "unsupported_server");
    assert!(ws
        .read(ROLES_FILE)
        .contains("Users = [\n    \"group:qa\",\n]"));
    assert_eq!(
        ws.json(&["status"])["project_roles"]["added"][0]["member"],
        "group:qa"
    );
}

#[test]
fn a_failed_add_skips_the_rest_and_keeps_them_in_the_file() {
    let ws = roles_ws();
    edited_roles(&ws, add_and_remove);
    ws.write_fixture(
        "faults.json",
        &json!({"POST /rest/api/2/project/DC/role/10001":
               {"kind": "generic", "message": "boom"}}),
    );
    let (report, _) = journaled_code(&ws, &["push"], 1);
    let ops = report["project_roles"]["ops"].as_array().unwrap();
    assert_eq!(ops[0]["status"], "failed", "{report:#}");
    assert_eq!(ops[1]["status"], "skipped", "{report:#}");
    let text = ws.read(ROLES_FILE);
    assert!(text.contains("\"user:ilya\""), "{text}");
    assert!(!text.contains("\"user:jane\""), "{text}");

    std::fs::remove_file(ws.fixtures.join("faults.json")).unwrap();
    let (report, calls) = journaled(&ws, &["push"]);
    assert_eq!(report["project_roles"]["ok"], true, "{report:#}");
    assert_eq!(role_calls(&calls).len(), 2, "{calls:?}");
}

#[test]
fn naming_the_roles_file_pushes_only_the_roles() {
    let ws = scheme_and_roles_ws();
    edited_scheme(&ws, grant_and_revoke);
    edited_roles(&ws, add_and_remove);
    let issue = ws
        .read(ws.issue_file())
        .replace("See DC-78 for the rollback plan.", "See DC-78 first.");
    ws.write(ws.issue_file(), &issue);
    let (report, calls) = journaled(&ws, &["push", ROLES_FILE]);
    assert!(
        report["results"].as_array().unwrap().is_empty(),
        "{report:#}"
    );
    assert!(report.get("permission_scheme").is_none(), "{report:#}");
    assert_eq!(report["project_roles"]["ok"], true, "{report:#}");
    assert_eq!(role_calls(&calls).len(), calls.len(), "{calls:?}");
    let status = ws.json(&["status"]);
    assert_eq!(status["dirty"][0]["key"], "DC-77", "{status:#}");
    assert_eq!(status["permission_scheme"]["state"], "dirty", "{status:#}");
}

#[test]
fn naming_both_files_pushes_both_and_no_issue() {
    let ws = scheme_and_roles_ws();
    edited_scheme(&ws, grant_and_revoke);
    edited_roles(&ws, add_and_remove);
    let issue = ws
        .read(ws.issue_file())
        .replace("See DC-78 for the rollback plan.", "See DC-78 first.");
    ws.write(ws.issue_file(), &issue);
    let (report, _) = journaled(&ws, &["push", SCHEME_FILE, ROLES_FILE]);
    assert!(
        report["results"].as_array().unwrap().is_empty(),
        "{report:#}"
    );
    assert_eq!(report["permission_scheme"]["ok"], true, "{report:#}");
    assert_eq!(report["project_roles"]["ok"], true, "{report:#}");
}

#[test]
fn naming_the_scheme_leaves_the_roles_alone_and_the_reverse() {
    let ws = scheme_and_roles_ws();
    edited_scheme(&ws, grant_and_revoke);
    edited_roles(&ws, add_and_remove);
    let (report, calls) = journaled(&ws, &["push", SCHEME_FILE]);
    assert!(report.get("project_roles").is_none(), "{report:#}");
    assert!(role_calls(&calls).is_empty(), "{calls:?}");
    assert_eq!(ws.json(&["status"])["project_roles"]["state"], "dirty");

    edited_scheme(&ws, |t| t.replace("    \"group:dc-ops\",\n", ""));
    let (report, calls) = journaled(&ws, &["push", ROLES_FILE]);
    assert!(report.get("permission_scheme").is_none(), "{report:#}");
    assert!(scheme_calls(&calls).is_empty(), "{calls:?}");
}

#[test]
fn another_commands_push_never_sends_the_roles() {
    let ws = roles_ws();
    edited_roles(&ws, add_and_remove);
    let (_, calls) = journaled(&ws, &["comment", "DC-77", "-m", "on it", "--push"]);
    assert_ne!(calls, [] as [serde_json::Value; 0]);
    assert!(role_calls(&calls).is_empty(), "{calls:?}");
}

#[test]
fn a_cloud_group_member_carries_its_id() {
    let ws = roles_ws_of(Deployment::Cloud);
    edited_roles(&ws, |t| t.replace("Users = []", "Users = [\"group:qa\"]"));
    let report = ws.json(&["push", "--dry-run"]);
    let op = &report["project_roles"]["ops"][0];
    assert_eq!(op["request"]["path"], "/rest/api/3/project/PROJ/role/10000");
    assert_eq!(
        op["request"]["body"],
        json!({"groupId": ["6e1d3c2a-0000-4000-8000-000000000003"]}),
        "{report:#}"
    );
    let report = ws.json(&["push"]);
    assert_eq!(report["project_roles"]["ok"], true, "{report:#}");
}
