use crate::workspace::{journaled, journaled_code, validate_against, Deployment, Ws, SCHEME_FILE};
use serde_json::{json, Value};
use std::path::Path;

/// The scheme fixtures plus a list of every scheme. Not the scheme tests'
/// directory: those must not start seeing a list.
fn with_permission_schemes(ws: &Ws) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/permission-schemes")
        .join(ws.deployment.dir());
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        std::fs::copy(entry.path(), ws.fixtures.join(entry.file_name())).unwrap();
    }
}

fn schemes_ws() -> Ws {
    let ws = Ws::of(Deployment::DataCenter);
    with_permission_schemes(&ws);
    ws.init();
    ws
}

fn scheme_names(ws: &Ws) -> Vec<String> {
    ws.json(&["permission-schemes"])["schemes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn permission_schemes_lists_them_and_marks_the_projects() {
    let ws = schemes_ws();
    let doc = ws.json(&["permission-schemes"]);
    assert_eq!(
        scheme_names(&ws),
        [
            "Default Permission Scheme",
            "Default software scheme",
            "Support"
        ]
    );
    assert_eq!(doc["current"], "10000");
    assert_eq!(doc["project"], "DC");
    validate_against("permission-schemes", &doc);

    let out = ws.cmd(&["permission-schemes"]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("* 10000  Default software scheme"), "{text}");
    assert!(text.contains("* used by DC"), "{text}");
}

#[test]
fn permission_scheme_show_prints_the_grants_as_the_file_spells_them() {
    let ws = schemes_ws();
    let doc = ws.json(&["permission-scheme", "show", "Support"]);
    assert_eq!(doc["scheme"]["id"], "10400");
    assert_eq!(
        doc["grants"],
        json!([
            {"permission": "ADMINISTER_PROJECTS", "holder": "projectRole:Administrators"},
            {"permission": "BROWSE_PROJECTS", "holder": "group:qa"},
            {"permission": "BROWSE_PROJECTS", "holder": "projectRole:Developers"},
        ])
    );
    validate_against("permission-scheme", &doc);
    let out = ws
        .cmd(&["permission-scheme", "show", "Support"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("  BROWSE_PROJECTS      projectRole:Developers"),
        "{text}"
    );
}

#[test]
fn permission_scheme_show_without_an_argument_is_the_projects_scheme() {
    let ws = schemes_ws();
    let doc = ws.json(&["permission-scheme", "show"]);
    assert_eq!(doc["scheme"]["name"], "Default software scheme");
}

#[test]
fn a_scheme_is_named_by_id_too() {
    let ws = schemes_ws();
    assert_eq!(
        ws.json(&["permission-scheme", "show", "10400"])["scheme"]["name"],
        "Support"
    );
    assert_eq!(
        ws.json(&["permission-scheme", "show", "0"])["scheme"]["name"],
        "Default Permission Scheme"
    );
}

#[test]
fn an_unknown_scheme_is_exit_2_and_hints_at_near_names() {
    let ws = schemes_ws();
    let err = ws.json_err(&["permission-scheme", "show", "supp"], 2);
    assert!(err["hint"].as_str().unwrap().contains("Support"), "{err}");
}

#[test]
fn an_account_that_may_not_read_schemes_is_exit_3() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    let err = ws.json_err(&["permission-schemes"], 3);
    assert_eq!(err["kind"], "auth", "{err}");
}

#[test]
fn permission_scheme_create_makes_an_empty_scheme() {
    let ws = schemes_ws();
    let (doc, calls) = journaled(&ws, &["permission-scheme", "create", "QA"]);
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(calls[0]["method"], "POST");
    assert_eq!(calls[0]["path"], "/rest/api/2/permissionscheme");
    assert_eq!(calls[0]["body"], json!({"name": "QA"}));
    assert_eq!(doc["scheme"]["name"], "QA");
    validate_against("permission-scheme-create", &doc);
    assert_eq!(scheme_names(&ws).len(), 4);
}

#[test]
fn permission_scheme_create_copies_the_grants() {
    let ws = schemes_ws();
    let (doc, calls) = journaled(
        &ws,
        &["permission-scheme", "create", "QA", "--copy-of", "Support"],
    );
    let grants = calls[0]["body"]["permissions"].as_array().unwrap();
    assert_eq!(grants.len(), 3, "{calls:?}");
    for g in grants {
        assert!(g.get("id").is_none(), "{g}");
        assert!(g["holder"].get("projectRole").is_none(), "{g}");
    }
    assert_eq!(doc["copied_grants"], 3);
    assert_eq!(
        ws.json(&["permission-scheme", "show", "QA"])["grants"],
        ws.json(&["permission-scheme", "show", "Support"])["grants"]
    );
}

#[test]
fn permission_scheme_create_refuses_a_name_that_exists() {
    let ws = schemes_ws();
    let (_, calls) = journaled_code(
        &ws,
        &["permission-scheme", "create", "default permission scheme"],
        2,
    );
    assert!(calls.is_empty(), "{calls:?}");
}

#[test]
fn permission_scheme_create_dry_run_sends_nothing() {
    let ws = schemes_ws();
    let (doc, calls) = journaled(
        &ws,
        &[
            "permission-scheme",
            "create",
            "QA",
            "--copy-of",
            "10400",
            "-n",
        ],
    );
    assert!(calls.is_empty(), "{calls:?}");
    assert_eq!(doc["done"], false);
    assert_eq!(doc["scheme"], Value::Null);
    assert_eq!(doc["requests"][0]["method"], "POST");
    validate_against("permission-scheme-create", &doc);
    assert_eq!(scheme_names(&ws).len(), 3);
}

#[test]
fn permission_scheme_edit_sends_name_and_description_and_no_grants() {
    let ws = schemes_ws();
    let (doc, calls) = journaled(
        &ws,
        &["permission-scheme", "edit", "Support", "--name", "Helpdesk"],
    );
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(calls[0]["method"], "PUT");
    assert_eq!(calls[0]["path"], "/rest/api/2/permissionscheme/10400");
    assert_eq!(
        calls[0]["body"],
        json!({"description": "", "name": "Helpdesk"})
    );
    assert_eq!(doc["scheme"]["name"], "Helpdesk");
    validate_against("permission-scheme-update", &doc);
    let shown = ws.json(&["permission-scheme", "show", "Helpdesk"]);
    assert_eq!(shown["grants"].as_array().unwrap().len(), 3);
}

#[test]
fn permission_scheme_edit_with_nothing_new_sends_nothing() {
    let ws = schemes_ws();
    let (doc, calls) = journaled(
        &ws,
        &["permission-scheme", "edit", "Support", "--name", "Support"],
    );
    assert!(calls.is_empty(), "{calls:?}");
    assert_eq!(doc["done"], false);
}

#[test]
fn permission_scheme_edit_refuses_another_schemes_name() {
    let ws = schemes_ws();
    let (_, calls) = journaled_code(
        &ws,
        &[
            "permission-scheme",
            "edit",
            "Support",
            "--name",
            "Default software scheme",
        ],
        2,
    );
    assert!(calls.is_empty(), "{calls:?}");
}

#[test]
fn a_create_the_server_accepts_and_ignores_is_exit_10() {
    let ws = schemes_ws();
    ws.write_fixture(
        "ignored.json",
        &json!(["POST /rest/api/2/permissionscheme"]),
    );
    let (_, calls) = journaled_code(&ws, &["permission-scheme", "create", "QA"], 10);
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(scheme_names(&ws).len(), 3);
}

#[test]
fn permission_scheme_assign_asks_first() {
    let ws = schemes_ws();
    let (_, calls) = journaled_code(&ws, &["permission-scheme", "assign", "Support"], 7);
    assert!(calls.is_empty(), "{calls:?}");
}

#[test]
fn permission_scheme_assign_sends_the_id_as_a_number() {
    let ws = schemes_ws();
    let (doc, calls) = journaled(&ws, &["permission-scheme", "assign", "Support", "--yes"]);
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(calls[0]["method"], "PUT");
    assert_eq!(calls[0]["path"], "/rest/api/2/project/DC/permissionscheme");
    assert_eq!(calls[0]["body"], json!({"id": 10400}));
    assert_eq!(doc["from"]["id"], "10000");
    assert_eq!(doc["to"]["id"], "10400");
    validate_against("permission-scheme-assign", &doc);
    assert_eq!(ws.json(&["permission-schemes"])["current"], "10400");
}

#[test]
fn permission_scheme_assign_rewrites_the_workspace_file() {
    let ws = schemes_ws();
    ws.json(&["pull"]);
    let doc = ws.json(&["permission-scheme", "assign", "Support", "--yes"]);
    assert_eq!(doc["file"], "written", "{doc:#}");
    let text = ws.read(SCHEME_FILE);
    assert!(text.contains("id = \"10400\""), "{text}");
    assert!(text.contains("\"group:qa\""), "{text}");
    assert!(ws.json(&["status"]).get("permission_scheme").is_none());
    let report = ws.json(&["pull"]);
    assert_eq!(
        report["permission_scheme"]["outcome"], "unchanged",
        "{report:#}"
    );
}

#[test]
fn permission_scheme_assign_refuses_over_local_edits() {
    let ws = schemes_ws();
    ws.json(&["pull"]);
    let edited = ws.read(SCHEME_FILE).replace("    \"reporter\",\n", "");
    ws.write(SCHEME_FILE, &edited);
    let (_, calls) = journaled_code(&ws, &["permission-scheme", "assign", "Support", "--yes"], 5);
    assert!(calls.is_empty(), "{calls:?}");
    assert_eq!(ws.read(SCHEME_FILE), edited);
}

#[test]
fn permission_scheme_assign_to_the_scheme_in_use_does_nothing() {
    let ws = schemes_ws();
    let (doc, calls) = journaled(
        &ws,
        &[
            "permission-scheme",
            "assign",
            "Default software scheme",
            "--yes",
        ],
    );
    assert!(calls.is_empty(), "{calls:?}");
    assert_eq!(doc["done"], false);
}

#[test]
fn permission_scheme_assign_to_another_project_writes_no_file() {
    let ws = schemes_ws();
    ws.json(&["pull"]);
    let before = ws.read(SCHEME_FILE);
    let (doc, calls) = journaled(
        &ws,
        &[
            "permission-scheme",
            "assign",
            "Support",
            "--project",
            "INFRA",
            "--yes",
        ],
    );
    assert_eq!(
        calls[0]["path"],
        "/rest/api/2/project/INFRA/permissionscheme"
    );
    assert_eq!(doc["file"], "none", "{doc:#}");
    assert_eq!(ws.read(SCHEME_FILE), before);
}

#[test]
fn permission_scheme_assign_dry_run_sends_nothing_and_writes_nothing() {
    let ws = schemes_ws();
    ws.json(&["pull"]);
    let before = ws.read(SCHEME_FILE);
    let (doc, calls) = journaled(&ws, &["permission-scheme", "assign", "Support", "-n"]);
    assert!(calls.is_empty(), "{calls:?}");
    assert_eq!(doc["file"], "left");
    assert_eq!(doc["requests"][0]["body"], json!({"id": 10400}));
    assert_eq!(ws.read(SCHEME_FILE), before);
}

#[test]
fn permission_scheme_delete_asks_first() {
    let ws = schemes_ws();
    let (_, calls) = journaled_code(&ws, &["permission-scheme", "delete", "Support"], 7);
    assert!(calls.is_empty(), "{calls:?}");
    let (doc, calls) = journaled(&ws, &["permission-scheme", "delete", "Support", "--yes"]);
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(calls[0]["method"], "DELETE");
    assert!(
        calls[0]["path"].as_str().unwrap().ends_with("/10400"),
        "{calls:?}"
    );
    validate_against("permission-scheme-delete", &doc);
    assert_eq!(scheme_names(&ws).len(), 2);
}

#[test]
fn permission_scheme_delete_refuses_the_projects_own_scheme() {
    let ws = schemes_ws();
    let (_, calls) = journaled_code(&ws, &["permission-scheme", "delete", "10000", "--yes"], 2);
    assert!(calls.is_empty(), "{calls:?}");
}

#[test]
fn a_delete_the_server_refuses_is_passed_on() {
    let ws = schemes_ws();
    ws.write_fixture(
        "faults.json",
        &json!({"DELETE /rest/api/2/permissionscheme/10400":
               {"kind": "generic", "message": "The scheme is in use by another project"}}),
    );
    let err = ws.json_err(&["permission-scheme", "delete", "Support", "--yes"], 1);
    assert!(err["message"].as_str().unwrap().contains("in use"), "{err}");
    assert_eq!(scheme_names(&ws).len(), 3);
}
