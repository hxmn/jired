use crate::workspace::{
    edited_scheme, grant_and_revoke, journaled, journaled_code, scheme_calls, validate_against,
    with_permission_scheme, Deployment, Ws, SCHEME_FILE,
};
use serde_json::Value;

/// Change the scheme on the "server".
fn mutate_scheme(ws: &Ws, f: impl Fn(&mut Vec<Value>)) {
    let path = ws.fixtures.join("permissionscheme.json");
    let mut scheme: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    f(scheme["permissions"].as_array_mut().unwrap());
    std::fs::write(&path, serde_json::to_string_pretty(&scheme).unwrap()).unwrap();
}

fn scheme_ws() -> Ws {
    let ws = Ws::of(Deployment::DataCenter);
    with_permission_scheme(&ws);
    ws.init();
    ws
}

/// The file, exactly as the milestone plan shows it.
const SCHEME_EXAMPLE: &str = r#"# Permission scheme of DC — written by `jired pull`, sent back by `jired push`.
#
# Each permission lists who holds it. Add a holder to grant it, remove one to
# revoke it, and `KEY = []` leaves it to nobody; `jired push --dry-run` shows
# the calls first. A scheme can be shared: every project that uses this one
# changes with it. `[scheme]` says which scheme this is and is read-only.
#
# Holders: anyone, reporter, assignee, projectLead, applicationRole[:KEY],
# group:NAME, projectRole:NAME, user:USERNAME (an account id on Cloud),
# userCustomField:FIELD_ID, groupCustomField:FIELD_ID. The comments here are
# jired's and are rewritten with the file: yours are not kept.

[scheme]
id = "10000"
name = "Default software scheme"
description = "The scheme new software projects are given."

[permissions]
# Administer Projects
ADMINISTER_PROJECTS = [
    "projectRole:Administrators",
]

# Assignable User
ASSIGNABLE_USER = [
    "projectRole:Developers",
    "user:jane",  # Jane D
]

# Browse Projects
BROWSE_PROJECTS = [
    "applicationRole:jira-software",
    "projectRole:Developers",
]

# Create Issues
CREATE_ISSUES = [
    "projectRole:Developers",
]

# Edit Issues
EDIT_ISSUES = [
    "group:dc-ops",
    "reporter",
]

# Manage Sprints
MANAGE_SPRINTS_PERMISSION = []
"#;

#[test]
fn a_project_pull_writes_the_permission_scheme() {
    let ws = scheme_ws();
    let report = ws.json(&["pull"]);
    assert_eq!(ws.read(SCHEME_FILE), SCHEME_EXAMPLE);
    let scheme = &report["permission_scheme"];
    assert_eq!(scheme["outcome"], "created", "{report:#}");
    assert_eq!(scheme["scheme"]["id"], "10000");
    assert_eq!(scheme["file"], SCHEME_FILE);
    assert_eq!(
        report["fetched"]["permission_scheme"]["status"],
        "refreshed"
    );
    validate_against("pull", &report);
    let fetch = ws.json(&["fetch"]);
    assert_eq!(
        fetch["permission_scheme"]["status"], "unchanged",
        "{fetch:#}"
    );
    validate_against("fetch", &fetch);

    let out = ws.cmd(&["pull"]).output().unwrap();
    assert!(out.status.success());
}

#[test]
fn a_new_scheme_is_named_in_the_pull_output() {
    let ws = scheme_ws();
    let out = ws.cmd(&["pull"]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("permission-scheme.toml  Default software scheme"),
        "{text}"
    );
}

#[test]
fn a_servers_grants_are_listed_under_the_scheme_in_one_column() {
    let ws = scheme_ws();
    ws.cmd(&["pull"]).assert().success();
    mutate_scheme(&ws, |grants| {
        let mut sprint = grants
            .iter()
            .find(|g| g["permission"] == "CREATE_ISSUES")
            .unwrap()
            .clone();
        sprint["id"] = serde_json::json!(19999);
        sprint["permission"] = serde_json::json!("MANAGE_SPRINTS_PERMISSION");
        grants.push(sprint);
        grants.retain(|g| !(g["permission"] == "EDIT_ISSUES" && g["holder"]["type"] == "reporter"));
    });
    let out = ws.cmd(&["pull"]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("+ MANAGE_SPRINTS_PERMISSION  projectRole:Developers\n"),
        "{text}"
    );
    assert!(
        text.contains("- EDIT_ISSUES                reporter\n"),
        "{text}"
    );
}

#[test]
fn an_account_that_may_not_read_the_scheme_pulls_without_one() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    let report = ws.json(&["pull"]);
    assert!(!ws.path().join(SCHEME_FILE).exists());
    assert!(report.get("permission_scheme").is_none(), "{report:#}");
    assert_eq!(
        report["fetched"]["permission_scheme"]["status"], "unavailable",
        "{report:#}"
    );
}

#[test]
fn re_pulling_an_unchanged_scheme_does_not_rewrite_the_file() {
    let ws = scheme_ws();
    ws.json(&["pull"]);
    let mine = format!("# my own note\n{}", ws.read(SCHEME_FILE));
    ws.write(SCHEME_FILE, &mine);
    let report = ws.json(&["pull"]);
    assert_eq!(
        report["permission_scheme"]["outcome"], "unchanged",
        "{report:#}"
    );
    assert_eq!(ws.read(SCHEME_FILE), mine);
}

#[test]
fn a_grant_added_on_the_server_merges_into_an_edited_file() {
    let ws = scheme_ws();
    ws.json(&["pull"]);
    let edited = ws.read(SCHEME_FILE).replace(
        "BROWSE_PROJECTS = [\n",
        "BROWSE_PROJECTS = [\n    \"group:qa\",\n",
    );
    ws.write(SCHEME_FILE, &edited);
    mutate_scheme(&ws, |grants| {
        grants.push(serde_json::json!({
            "id": 10050, "permission": "CREATE_ISSUES",
            "holder": {"type": "group", "parameter": "jira-administrators",
                       "group": {"name": "jira-administrators"}}
        }));
    });
    let report = ws.json(&["pull"]);
    let scheme = &report["permission_scheme"];
    assert_eq!(scheme["outcome"], "updated", "{report:#}");
    assert_eq!(
        scheme["added"],
        serde_json::json!([{"permission": "CREATE_ISSUES", "holder": "group:jira-administrators"}])
    );
    assert_eq!(scheme["local_edits"], 1);
    let text = ws.read(SCHEME_FILE);
    assert!(text.contains("\"group:qa\""), "{text}");
    assert!(text.contains("\"group:jira-administrators\""), "{text}");

    let out = ws.cmd(&["pull"]).output().unwrap();
    assert!(out.status.success());
}

#[test]
fn a_grant_revoked_on_the_server_leaves_the_file_too() {
    let ws = scheme_ws();
    ws.json(&["pull"]);
    mutate_scheme(&ws, |grants| {
        grants.retain(|g| g["permission"] != "EDIT_ISSUES");
    });
    let report = ws.json(&["pull"]);
    let scheme = &report["permission_scheme"];
    assert_eq!(scheme["outcome"], "updated", "{report:#}");
    assert_eq!(scheme["removed"].as_array().unwrap().len(), 2, "{report:#}");
    assert!(ws.read(SCHEME_FILE).contains("EDIT_ISSUES = []\n"));
}

#[test]
fn a_named_pull_leaves_the_scheme_alone() {
    let ws = scheme_ws();
    let report = ws.json(&["pull", "DC-77"]);
    assert!(!ws.path().join(SCHEME_FILE).exists());
    assert!(report.get("permission_scheme").is_none(), "{report:#}");
}

#[test]
fn a_dry_run_pull_writes_no_scheme_file() {
    let ws = scheme_ws();
    let report = ws.json(&["pull", "--dry-run"]);
    assert_eq!(
        report["permission_scheme"]["outcome"], "created",
        "{report:#}"
    );
    assert!(!ws.path().join(SCHEME_FILE).exists());
}

#[test]
fn strategy_theirs_discards_the_schemes_local_edits() {
    let ws = scheme_ws();
    ws.json(&["pull"]);
    let edited = ws.read(SCHEME_FILE).replace("    \"reporter\",\n", "");
    ws.write(SCHEME_FILE, &edited);
    let report = ws.json(&["pull", "--strategy", "theirs", "--yes"]);
    assert_eq!(
        report["permission_scheme"]["outcome"], "updated",
        "{report:#}"
    );
    assert_eq!(ws.read(SCHEME_FILE), SCHEME_EXAMPLE);
}

#[test]
fn a_scheme_file_with_no_synced_copy_is_left_alone() {
    let ws = scheme_ws();
    ws.json(&["pull"]);
    let edited = ws.read(SCHEME_FILE).replace("    \"reporter\",\n", "");
    ws.write(SCHEME_FILE, &edited);
    std::fs::remove_file(ws.path().join(".jired/state.db")).unwrap();
    let report = ws.json(&["pull"]);
    assert_eq!(
        report["permission_scheme"]["outcome"], "unsynced",
        "{report:#}"
    );
    assert!(
        report["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w.as_str().unwrap().contains("no synced copy")),
        "{report:#}"
    );
    assert_eq!(ws.read(SCHEME_FILE), edited);
}

#[test]
fn permissions_sync_off_writes_no_scheme() {
    let ws = scheme_ws();
    let out = ws
        .cmd(&["pull"])
        .arg("--json")
        .env("JIRED_PERMISSIONS_SYNC", "false")
        .output()
        .unwrap();
    assert!(out.status.success());
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(report.get("permission_scheme").is_none(), "{report:#}");
    assert!(!ws.path().join(SCHEME_FILE).exists());
}

#[test]
fn the_scheme_is_written_on_cloud_too() {
    let ws = Ws::of(Deployment::Cloud);
    with_permission_scheme(&ws);
    ws.init();
    ws.json(&["pull"]);
    let text = ws.read(SCHEME_FILE);
    assert!(text.starts_with("# Permission scheme of PROJ"), "{text}");
    assert!(
        text.contains("    \"user:5b1af9jane\",  # Jane D\n"),
        "{text}"
    );
    assert!(text.contains("    \"group:dc-ops\",\n"), "{text}");
}

#[test]
fn status_lists_the_schemes_local_edits() {
    let ws = scheme_ws();
    ws.json(&["pull"]);
    let status = ws.json(&["status"]);
    assert!(status.get("permission_scheme").is_none(), "{status:#}");

    let edited = ws
        .read(SCHEME_FILE)
        .replace("    \"reporter\",\n", "")
        .replace(
            "MANAGE_SPRINTS_PERMISSION = []",
            "MANAGE_SPRINTS_PERMISSION = [\"projectRole:Developers\"]",
        );
    ws.write(SCHEME_FILE, &edited);
    let status = ws.json(&["status"]);
    let scheme = &status["permission_scheme"];
    assert_eq!(scheme["state"], "dirty", "{status:#}");
    assert_eq!(
        scheme["added"],
        serde_json::json!([{"permission": "MANAGE_SPRINTS_PERMISSION", "holder": "projectRole:Developers"}])
    );
    assert_eq!(
        scheme["removed"],
        serde_json::json!([{"permission": "EDIT_ISSUES", "holder": "reporter"}])
    );
    validate_against("status", &status);

    let out = ws.cmd(&["status"]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("permission-scheme.toml has local edits:"),
        "{text}"
    );
    // 25 is MANAGE_SPRINTS_PERMISSION, the longest permission listed (ADR-0048).
    assert!(
        text.contains(&format!("  - {:<25}  reporter\n", "EDIT_ISSUES")),
        "{text}"
    );
}

#[test]
fn status_names_an_unknown_permission() {
    let ws = scheme_ws();
    ws.json(&["pull"]);
    let edited = format!("{}EDIT_ISUES = [\"reporter\"]\n", ws.read(SCHEME_FILE));
    ws.write(SCHEME_FILE, &edited);
    let status = ws.json(&["status"]);
    let scheme = &status["permission_scheme"];
    assert_eq!(scheme["state"], "invalid", "{status:#}");
    assert!(
        scheme["problems"][0]
            .as_str()
            .unwrap()
            .contains("`EDIT_ISUES` is not a permission"),
        "{status:#}"
    );
}

#[test]
fn a_pull_with_scheme_edits_pending_does_not_end_on_nothing_to_push() {
    let ws = scheme_ws();
    ws.json(&["pull"]);
    let edited = ws.read(SCHEME_FILE).replace("    \"reporter\",\n", "");
    ws.write(SCHEME_FILE, &edited);
    let report = ws.json(&["pull"]);
    assert_eq!(report["state"]["clean"], false, "{report:#}");
    assert_eq!(report["state"]["permission_scheme"]["state"], "dirty");
    let out = ws.cmd(&["pull"]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(!text.contains("nothing to push"), "{text}");
}

#[test]
fn push_dry_run_shows_the_grant_calls_and_sends_nothing() {
    let ws = scheme_ws();
    edited_scheme(&ws, grant_and_revoke);
    let (report, calls) = journaled(&ws, &["push", "--dry-run"]);
    assert!(calls.is_empty(), "{calls:?}");
    let scheme = &report["permission_scheme"];
    assert_eq!(scheme["key"], SCHEME_FILE, "{report:#}");
    let ops = scheme["ops"].as_array().unwrap();
    assert_eq!(ops.len(), 2, "{report:#}");
    assert_eq!(ops[0]["kind"], "grant_permission");
    assert_eq!(ops[0]["status"], "planned");
    assert_eq!(ops[0]["summary"], "CREATE_ISSUES to projectRole:Users");
    assert_eq!(ops[0]["request"]["method"], "POST");
    assert_eq!(
        ops[0]["request"]["path"],
        "/rest/api/2/permissionscheme/10000/permission"
    );
    assert_eq!(
        ops[0]["request"]["body"],
        serde_json::json!({"holder": {"type": "projectRole", "parameter": "10000"},
                           "permission": "CREATE_ISSUES"})
    );
    assert_eq!(ops[1]["kind"], "revoke_permission");
    assert_eq!(ops[1]["request"]["method"], "DELETE");
    assert_eq!(
        ops[1]["request"]["path"],
        "/rest/api/2/permissionscheme/10000/permission/10011"
    );
    validate_against("push", &report);
    assert_eq!(ws.json(&["status"])["permission_scheme"]["state"], "dirty");
}

#[test]
fn push_grants_then_revokes_and_leaves_the_scheme_clean() {
    let ws = scheme_ws();
    edited_scheme(&ws, grant_and_revoke);
    let (report, calls) = journaled(&ws, &["push"]);
    let scheme = &report["permission_scheme"];
    assert_eq!(scheme["ok"], true, "{report:#}");
    assert_eq!(report["summary"]["ok"], 1, "{report:#}");
    let sent = scheme_calls(&calls);
    assert_eq!(sent.len(), 2, "{calls:?}");
    assert_eq!(sent[0]["method"], "POST");
    assert_eq!(sent[1]["method"], "DELETE");
    assert!(sent[1]["path"]
        .as_str()
        .unwrap()
        .ends_with("/permission/10011"));
    validate_against("push", &report);

    let status = ws.json(&["status"]);
    assert!(status.get("permission_scheme").is_none(), "{status:#}");
    let text = ws.read(SCHEME_FILE);
    assert!(text.contains("    \"projectRole:Users\",\n"), "{text}");
    assert!(!text.contains("\"reporter\""), "{text}");
    let (again, calls) = journaled(&ws, &["push"]);
    assert!(again.get("permission_scheme").is_none(), "{again:#}");
    assert_eq!(scheme_calls(&calls), [] as [&serde_json::Value; 0]);
}

#[test]
fn a_user_is_granted_by_key_on_data_center() {
    let ws = scheme_ws();
    edited_scheme(&ws, |t| {
        t.replace("EDIT_ISSUES = [\n", "EDIT_ISSUES = [\n    \"user:ilya\",\n")
    });
    let (report, _) = journaled(&ws, &["push", "--dry-run"]);
    assert_eq!(
        report["permission_scheme"]["ops"][0]["request"]["body"]["holder"],
        serde_json::json!({"type": "user", "parameter": "JIRAUSER10100"}),
        "{report:#}"
    );
    let report = ws.json(&["push"]);
    assert_eq!(report["permission_scheme"]["ok"], true, "{report:#}");
    let text = ws.read(SCHEME_FILE);
    assert!(text.contains("    \"user:ilya\",  # Ilya A\n"), "{text}");
}

#[test]
fn an_unknown_permission_is_refused_before_anything_is_sent() {
    let ws = scheme_ws();
    edited_scheme(&ws, |t| format!("{t}EDIT_ISUES = [\"reporter\"]\n"));
    let (report, calls) = journaled_code(&ws, &["push"], 2);
    assert!(calls.is_empty(), "{calls:?}");
    let scheme = &report["permission_scheme"];
    assert_eq!(scheme["ok"], false);
    assert_eq!(scheme["error_kind"], "usage");
    assert!(
        scheme["error"].as_str().unwrap().contains("`EDIT_ISUES`"),
        "{report:#}"
    );
    assert!(ws.read(SCHEME_FILE).contains("EDIT_ISUES"));
}

#[test]
fn a_group_the_server_does_not_have_is_refused_before_anything_is_sent() {
    let ws = scheme_ws();
    edited_scheme(&ws, |t| {
        t.replace(
            "EDIT_ISSUES = [\n",
            "EDIT_ISSUES = [\n    \"group:nobody\",\n",
        )
    });
    let (report, calls) = journaled_code(&ws, &["push"], 2);
    assert!(calls.is_empty(), "{calls:?}");
    assert!(
        report["permission_scheme"]["error"]
            .as_str()
            .unwrap()
            .contains("no group named `nobody`"),
        "{report:#}"
    );
}

#[test]
fn a_role_the_project_does_not_have_names_the_ones_it_does() {
    let ws = scheme_ws();
    edited_scheme(&ws, |t| {
        t.replace(
            "EDIT_ISSUES = [\n",
            "EDIT_ISSUES = [\n    \"projectRole:Testers\",\n",
        )
    });
    let (report, calls) = journaled_code(&ws, &["push"], 2);
    assert!(calls.is_empty(), "{calls:?}");
    assert!(
        report["permission_scheme"]["error"]
            .as_str()
            .unwrap()
            .contains("no role `Testers` (it has: Administrators, Developers, Users)"),
        "{report:#}"
    );
}

#[test]
fn a_deleted_permission_line_is_not_read_as_revoke_everything() {
    let ws = scheme_ws();
    edited_scheme(&ws, |t| {
        t.replace(
            "# Edit Issues\nEDIT_ISSUES = [\n    \"group:dc-ops\",\n    \"reporter\",\n]\n",
            "",
        )
    });
    let (report, calls) = journaled_code(&ws, &["push"], 2);
    assert!(calls.is_empty(), "{calls:?}");
    assert!(
        report["permission_scheme"]["error"]
            .as_str()
            .unwrap()
            .contains("`EDIT_ISSUES = []`"),
        "{report:#}"
    );
}

#[test]
fn a_scheme_the_server_changed_is_refused_as_stale() {
    let ws = scheme_ws();
    edited_scheme(&ws, grant_and_revoke);
    mutate_scheme(&ws, |grants| {
        grants.push(serde_json::json!({
            "id": 10060, "permission": "BROWSE_PROJECTS",
            "holder": {"type": "group", "parameter": "qa", "group": {"name": "qa"}}
        }));
    });
    let (report, calls) = journaled_code(&ws, &["push"], 5);
    assert!(calls.is_empty(), "{calls:?}");
    assert_eq!(
        report["permission_scheme"]["error_kind"], "conflict",
        "{report:#}"
    );

    let (report, calls) = journaled(&ws, &["push", "--force"]);
    assert_eq!(report["permission_scheme"]["ok"], true, "{report:#}");
    assert_eq!(scheme_calls(&calls).len(), 2, "{calls:?}");
    let text = ws.read(SCHEME_FILE);
    assert!(text.contains("\"group:qa\""), "{text}");
    assert!(text.contains("\"projectRole:Users\""), "{text}");
    assert!(ws.json(&["status"]).get("permission_scheme").is_none());
}

#[test]
fn a_grant_the_server_accepts_and_ignores_is_exit_10() {
    let ws = scheme_ws();
    edited_scheme(&ws, |t| {
        t.replace(
            "CREATE_ISSUES = [\n",
            "CREATE_ISSUES = [\n    \"projectRole:Users\",\n",
        )
    });
    ws.write_fixture(
        "ignored.json",
        &serde_json::json!(["POST /rest/api/2/permissionscheme/10000/permission"]),
    );
    let (report, _) = journaled_code(&ws, &["push"], 10);
    let scheme = &report["permission_scheme"];
    assert_eq!(scheme["ops"][0]["status"], "failed", "{report:#}");
    assert_eq!(scheme["error_kind"], "unsupported_server");
    assert!(ws.read(SCHEME_FILE).contains("\"projectRole:Users\""));
    assert_eq!(
        ws.json(&["status"])["permission_scheme"]["added"][0]["holder"],
        "projectRole:Users"
    );
}

#[test]
fn a_failed_grant_skips_the_rest_and_keeps_them_in_the_file() {
    let ws = scheme_ws();
    edited_scheme(&ws, grant_and_revoke);
    ws.write_fixture(
        "faults.json",
        &serde_json::json!({
            "DELETE /rest/api/2/permissionscheme/10000/permission/10011":
                {"kind": "generic", "message": "boom"}
        }),
    );
    let (report, _) = journaled_code(&ws, &["push"], 1);
    let ops = report["permission_scheme"]["ops"].as_array().unwrap();
    assert_eq!(ops[0]["status"], "done", "{report:#}");
    assert_eq!(ops[1]["status"], "failed", "{report:#}");
    assert!(!ws.read(SCHEME_FILE).contains("\"reporter\""));

    std::fs::remove_file(ws.fixtures.join("faults.json")).unwrap();
    let (report, calls) = journaled(&ws, &["push"]);
    assert_eq!(report["permission_scheme"]["ok"], true, "{report:#}");
    let sent = scheme_calls(&calls);
    assert_eq!(sent.len(), 1, "only the revoke is left: {calls:?}");
    assert_eq!(sent[0]["method"], "DELETE");
}

#[test]
fn naming_the_file_pushes_only_the_scheme() {
    let ws = scheme_ws();
    edited_scheme(&ws, grant_and_revoke);
    let issue = ws
        .read(ws.issue_file())
        .replace("See DC-78 for the rollback plan.", "See DC-78 first.");
    ws.write(ws.issue_file(), &issue);
    let (report, calls) = journaled(&ws, &["push", SCHEME_FILE]);
    assert!(
        report["results"].as_array().unwrap().is_empty(),
        "{report:#}"
    );
    assert_eq!(report["permission_scheme"]["ok"], true, "{report:#}");
    assert_eq!(scheme_calls(&calls).len(), calls.len(), "{calls:?}");
    let status = ws.json(&["status"]);
    assert_eq!(status["dirty"][0]["key"], "DC-77", "{status:#}");
}

#[test]
fn naming_an_issue_leaves_the_scheme_alone() {
    let ws = scheme_ws();
    edited_scheme(&ws, grant_and_revoke);
    let issue = ws
        .read(ws.issue_file())
        .replace("See DC-78 for the rollback plan.", "See DC-78 first.");
    ws.write(ws.issue_file(), &issue);
    let (report, calls) = journaled(&ws, &["push", "DC-77"]);
    assert!(report.get("permission_scheme").is_none(), "{report:#}");
    assert!(scheme_calls(&calls).is_empty(), "{calls:?}");
    assert_eq!(ws.json(&["status"])["permission_scheme"]["state"], "dirty");
}

#[test]
fn another_commands_push_never_sends_the_scheme() {
    let ws = scheme_ws();
    edited_scheme(&ws, grant_and_revoke);
    let (_, calls) = journaled(&ws, &["comment", "DC-77", "-m", "on it", "--push"]);
    assert_ne!(calls, [] as [serde_json::Value; 0]);
    assert!(scheme_calls(&calls).is_empty(), "{calls:?}");
}

#[test]
fn a_cloud_group_grant_carries_its_id() {
    let ws = Ws::of(Deployment::Cloud);
    with_permission_scheme(&ws);
    ws.init();
    edited_scheme(&ws, |t| {
        t.replace(
            "CREATE_ISSUES = [\n",
            "CREATE_ISSUES = [\n    \"group:qa\",\n",
        )
    });
    let report = ws.json(&["push", "--dry-run"]);
    let op = &report["permission_scheme"]["ops"][0];
    assert_eq!(
        op["request"]["path"],
        "/rest/api/3/permissionscheme/10000/permission"
    );
    assert_eq!(
        op["request"]["body"]["holder"],
        serde_json::json!({"type": "group", "parameter": "qa",
                           "value": "6e1d3c2a-0000-4000-8000-000000000003"}),
        "{report:#}"
    );
    let report = ws.json(&["push"]);
    assert_eq!(report["permission_scheme"]["ok"], true, "{report:#}");
}
