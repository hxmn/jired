use crate::workspace::{names_in, validate_against, Deployment, Ws};
use serde_json::{json, Value};

fn listing_ws(deployment: Deployment) -> Ws {
    let ws = Ws::of(deployment);
    ws.init();
    ws
}

/// `fetch-spec` writes what the server says about its own API, under a name
/// that says which server and which version said it.
#[test]
fn fetch_spec_writes_one_file_per_described_rest_module() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();

    let out = ws.path().join("specs");
    let report = ws.json(&["fetch-spec", "--output", out.to_str().unwrap()]);

    assert_eq!(report["version"], "10.7.4");
    assert_eq!(report["deployment"], "datacenter");

    let names: Vec<&str> = report["specs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["module"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["api-2", "agile-1.0"]);

    let agile = &report["specs"][1];
    assert_eq!(agile["path"], "/rest/agile/1.0/application.wadl");

    let file = out.join("jira.corp.example-datacenter-10.7.4-api-2.wadl");
    let text = std::fs::read_to_string(&file).unwrap_or_else(|e| {
        panic!("{} was not written: {e}", file.display());
    });
    assert!(text.starts_with("<?xml"), "not a WADL:\n{text}");
    // Jersey 2 nests resources under `base`, so no `path="api/2/search"` here (SPEC-0013).
    assert!(text.contains(r#"id="searchUsingSearchRequest""#), "{text}");
    // macOS reaches its temp directory through a symlink, so compare files (SPEC-0014).
    assert_eq!(
        std::fs::canonicalize(report["specs"][0]["file"].as_str().unwrap()).unwrap(),
        std::fs::canonicalize(&file).unwrap()
    );
    assert_eq!(report["specs"][0]["bytes"], text.len());

    assert_eq!(report["skipped"][0]["module"], "auth-1");
    assert!(!out
        .join("jira.corp.example-datacenter-10.7.4-auth-1.wadl")
        .exists());
}

/// Cloud serves no WADL, and the answer worth giving is where the document it
/// does have lives — not a bare refusal.
#[test]
fn fetch_spec_on_cloud_points_at_the_published_openapi() {
    let ws = Ws::new();
    ws.init();

    let err = ws.json_err(&["fetch-spec", "--output", "specs"], 10);
    assert_eq!(err["kind"], "unsupported_server");
    assert!(
        err["hint"]
            .as_str()
            .unwrap()
            .contains("developer.atlassian.com/cloud/jira/platform/swagger-v3.v3.json"),
        "{err}"
    );
    assert!(!ws.path().join("specs").exists());
}

#[test]
fn issue_types_lists_every_type_by_name() {
    let ws = listing_ws(Deployment::DataCenter);
    let doc = ws.json(&["issue-types"]);
    assert_eq!(
        names_in(&doc, "issue_types"),
        ["Bug", "Epic", "Improvement", "Story", "Sub-task", "Task"]
    );
    assert_eq!(doc["query"], Value::Null);
    assert_eq!(doc["project"], Value::Null);
    let subtask = &doc["issue_types"][4];
    assert_eq!(subtask["id"], "5");
    assert_eq!(subtask["subtask"], true);
    // Data Center has no hierarchy number to give (SPEC-0013).
    assert_eq!(subtask["hierarchy_level"], Value::Null);
    validate_against("issue-types", &doc);
}

#[test]
fn issue_types_narrow_by_kind_and_text() {
    let ws = listing_ws(Deployment::Cloud);
    let doc = ws.json(&["issue-types", "--subtask"]);
    assert_eq!(names_in(&doc, "issue_types"), ["Sub-task"]);
    assert_eq!(doc["issue_types"][0]["hierarchy_level"], -1);

    let doc = ws.json(&["issue-types", "--standard"]);
    assert!(!names_in(&doc, "issue_types").contains(&"Sub-task".to_string()));

    let doc = ws.json(&["issue-types", "EP"]);
    assert_eq!(names_in(&doc, "issue_types"), ["Epic"]);
    assert_eq!(doc["issue_types"][0]["hierarchy_level"], 1);
    assert_eq!(doc["query"], "EP");

    let doc = ws.json(&["issue-types", "spike"]);
    assert_eq!(doc["issue_types"][0]["scope_project"], "10001");

    let doc = ws.json(&["issue-types", "10004"]);
    assert_eq!(names_in(&doc, "issue_types"), ["Bug"]);

    ws.cmd(&["issue-types", "--subtask", "--standard"])
        .assert()
        .code(2);
}

#[test]
fn issue_types_for_a_project_are_the_ones_it_can_create() {
    for (deployment, project, expected) in [
        (
            Deployment::DataCenter,
            "DC",
            &["Bug", "Sub-task", "Task"][..],
        ),
        (
            Deployment::Cloud,
            "PROJ",
            &["Epic", "Story", "Sub-task", "Task"][..],
        ),
    ] {
        let ws = listing_ws(deployment);
        let doc = ws.json(&["issue-types", "--for-project", project]);
        assert_eq!(names_in(&doc, "issue_types"), expected, "{deployment:?}");
        assert_eq!(doc["project"], project);
        validate_against("issue-types", &doc);
    }
}

#[test]
fn issue_types_for_a_project_there_is_not_is_a_usage_error() {
    let ws = listing_ws(Deployment::DataCenter);
    let err = ws.json_err(&["issue-types", "--for-project", "NOPE"], 2);
    assert!(err["message"].as_str().unwrap().contains("NOPE"), "{err}");
}

#[test]
fn statuses_carry_the_category_list_takes() {
    for deployment in [Deployment::DataCenter, Deployment::Cloud] {
        let ws = listing_ws(deployment);
        let doc = ws.json(&["statuses"]);
        let in_progress = doc["statuses"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["name"] == "In Progress")
            .unwrap_or_else(|| panic!("{doc:#}"));
        assert_eq!(in_progress["id"], "3");
        // Cloud's search spells it IN_PROGRESS; both read as the key (SPEC-0013).
        assert_eq!(in_progress["category"], "indeterminate", "{deployment:?}");
        assert_eq!(doc["by_issue_type"], Value::Null);
        validate_against("statuses", &doc);
    }
}

#[test]
fn statuses_for_a_project_say_which_type_uses_each() {
    let ws = listing_ws(Deployment::DataCenter);
    let doc = ws.json(&["statuses", "--for-project", "DC"]);
    assert_eq!(
        names_in(&doc, "statuses"),
        [
            "Closed",
            "Done",
            "In Progress",
            "In Review",
            "Open",
            "Reopened",
            "Resolved"
        ]
    );
    assert_eq!(
        doc["by_issue_type"]["Task"],
        json!(["1", "3", "10100", "10001"])
    );
    assert_eq!(doc["by_issue_type"]["Sub-task"], json!(["1", "3", "10001"]));
    validate_against("statuses", &doc);

    let doc = ws.json(&["statuses", "--for-project", "DC", "review"]);
    assert_eq!(names_in(&doc, "statuses"), ["In Review"]);
    assert_eq!(doc["by_issue_type"], json!({"Task": ["10100"]}));

    let text = ws
        .cmd(&["statuses", "--for-project", "DC"])
        .output()
        .unwrap();
    let text = String::from_utf8(text.stdout).unwrap();
    assert!(text.contains("Sub-task: Open, In Progress, Done"), "{text}");
}

#[test]
fn priorities_keep_the_servers_ranking() {
    for deployment in [Deployment::DataCenter, Deployment::Cloud] {
        let ws = listing_ws(deployment);
        let doc = ws.json(&["priorities"]);
        assert_eq!(
            names_in(&doc, "priorities"),
            ["Highest", "High", "Medium", "Low", "Lowest"],
            "{deployment:?}"
        );
        validate_against("priorities", &doc);
    }
    let ws = listing_ws(Deployment::DataCenter);
    let text = ws.cmd(&["priorities"]).output().unwrap();
    let first = String::from_utf8(text.stdout).unwrap();
    assert!(first.lines().next().unwrap().contains("Highest"), "{first}");
}

#[test]
fn resolutions_say_which_is_the_default_where_the_server_does() {
    let ws = listing_ws(Deployment::Cloud);
    let doc = ws.json(&["resolutions"]);
    assert_eq!(
        names_in(&doc, "resolutions"),
        ["Done", "Won't Do", "Duplicate", "Cannot Reproduce"]
    );
    assert_eq!(doc["resolutions"][0]["default"], true);
    assert_eq!(doc["resolutions"][1]["default"], false);
    validate_against("resolutions", &doc);

    let ws = listing_ws(Deployment::DataCenter);
    let doc = ws.json(&["resolutions"]);
    assert_eq!(doc["resolutions"][0]["name"], "Fixed");
    assert_eq!(doc["resolutions"][0]["default"], Value::Null);
    validate_against("resolutions", &doc);
}

#[test]
fn link_types_list_both_directions_and_match_either() {
    let ws = listing_ws(Deployment::DataCenter);
    let doc = ws.json(&["link-types"]);
    assert_eq!(
        names_in(&doc, "link_types"),
        ["Blocks", "Cloners", "Duplicate", "Relates"]
    );
    validate_against("link-types", &doc);

    let doc = ws.json(&["link-types", "blocked by"]);
    assert_eq!(
        doc["link_types"],
        json!([{"id": "10000", "name": "Blocks", "outward": "blocks", "inward": "is blocked by"}])
    );
    assert_eq!(doc["query"], "blocked by");

    let doc = ws.json(&["link-types", "nothing like it"]);
    assert_eq!(doc["link_types"], json!([]));
}
