use crate::workspace::{journaled, journaled_code, validate_against, Deployment, Ws};
use serde_json::{json, Value};
use std::path::Path;

/// The users and groups the shared fixtures do not record, for a test that
/// wants them: without them the "server" refuses to show its directory, as a
/// server refuses an account that may not browse users.
fn with_directory(ws: &Ws) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/directory")
        .join(ws.deployment.dir());
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        std::fs::copy(entry.path(), ws.fixtures.join(entry.file_name())).unwrap();
    }
}

fn directory_ws(deployment: Deployment) -> Ws {
    let ws = Ws::of(deployment);
    with_directory(&ws);
    ws.init();
    ws
}

/// The "server's" directory as it stands, after the commands of a test.
fn directory_on_server(ws: &Ws) -> Value {
    serde_json::from_str(&std::fs::read_to_string(ws.fixtures.join("directory.json")).unwrap())
        .unwrap()
}

fn has_user(ws: &Ws, id: &str) -> bool {
    directory_on_server(ws)["users"]
        .as_array()
        .unwrap()
        .iter()
        .any(|u| u["id"] == id)
}

fn members_of(ws: &Ws, group: &str) -> Value {
    directory_on_server(ws)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["name"] == group)
        .map_or(Value::Null, |g| g["members"].clone())
}

#[test]
fn user_show_prints_a_user_with_their_groups() {
    let ws = directory_ws(Deployment::DataCenter);
    let doc = ws.json(&["user", "show", "jane"]);
    let user = &doc["user"];
    assert_eq!(user["id"], "jane");
    assert_eq!(user["key"], "JIRAUSER10101");
    assert_eq!(user["display_name"], "Jane D");
    assert_eq!(user["groups"], json!(["dc-ops"]));
    assert_eq!(user["mention"], "@[Jane D](jane)");
    assert_eq!(user["active"], true);
    validate_against("user", &doc);

    let out = ws.cmd(&["user", "show", "jane"]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("JIRAUSER10101"), "{text}");
    assert!(text.contains("dc-ops"), "{text}");
    assert!(text.contains("Jira Software"), "{text}");
}

#[test]
fn user_show_reads_a_mention() {
    let ws = directory_ws(Deployment::DataCenter);
    assert_eq!(
        ws.json(&["user", "show", "@[Jane D](jane)"]),
        ws.json(&["user", "show", "jane"])
    );
}

#[test]
fn user_show_of_nobody_is_exit_2_and_says_how_to_look() {
    let ws = directory_ws(Deployment::DataCenter);
    let err = ws.json_err(&["user", "show", "nobody"], 2);
    assert_eq!(err["kind"], "usage", "{err}");
    assert!(err["message"].as_str().unwrap().contains("nobody"), "{err}");
    assert!(
        err["hint"]
            .as_str()
            .unwrap()
            .contains("jired user find nobody"),
        "{err}"
    );
}

#[test]
fn user_find_matches_name_and_email() {
    let ws = directory_ws(Deployment::DataCenter);
    let doc = ws.json(&["user", "find", "corp.example"]);
    let ids: Vec<&str> = doc["users"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["ilya", "jane", "omar"]);
    assert_eq!(doc["users"][2]["active"], false);
    validate_against("user-search", &doc);

    let out = ws.cmd(&["user", "find", "omar"]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("inactive"), "{text}");

    let none = ws.json(&["user", "find", "zz-nobody"]);
    assert_eq!(none["users"], json!([]));
}

#[test]
fn an_account_that_may_not_browse_users_is_exit_3() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    let err = ws.json_err(&["user", "show", "jane"], 3);
    assert_eq!(err["kind"], "auth", "{err}");
}

#[test]
fn user_show_on_cloud_has_no_key() {
    let ws = directory_ws(Deployment::Cloud);
    let doc = ws.json(&["user", "show", "5b1af9jane"]);
    assert_eq!(doc["user"]["key"], Value::Null);
    assert_eq!(doc["user"]["mention"], "@[Jane D](5b1af9jane)");
    validate_against("user", &doc);
    let out = ws.cmd(&["user", "show", "5b1af9jane"]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(!text.contains("key"), "{text}");
}

#[test]
fn user_create_dry_run_shows_the_calls_and_sends_nothing() {
    let ws = directory_ws(Deployment::DataCenter);
    let args = [
        "user",
        "create",
        "--email",
        "nina@corp.example",
        "--name",
        "Nina P",
        "--username",
        "nina",
        "--group",
        "qa",
        "-n",
    ];
    let (doc, calls) = journaled(&ws, &args);
    assert!(calls.is_empty(), "{calls:?}");
    assert_eq!(doc["dry_run"], true);
    assert_eq!(doc["done"], false);
    assert_eq!(doc["requests"].as_array().unwrap().len(), 2, "{doc:#}");
    assert_eq!(
        doc["requests"][1]["path"],
        "/rest/api/2/group/user?groupname=qa"
    );
    assert!(!has_user(&ws, "nina"));
    validate_against("user-create", &doc);
}

#[test]
fn user_create_makes_the_user_and_adds_the_groups() {
    let ws = directory_ws(Deployment::DataCenter);
    let (doc, calls) = journaled(
        &ws,
        &[
            "user",
            "create",
            "--email",
            "nina@corp.example",
            "--name",
            "Nina P",
            "--username",
            "nina",
            "--group",
            "qa",
        ],
    );
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert_eq!(calls[0]["method"], "POST");
    assert_eq!(calls[0]["path"], "/rest/api/2/user");
    assert_eq!(
        calls[0]["body"],
        json!({"name":"nina","displayName":"Nina P","emailAddress":"nina@corp.example","notification":false})
    );
    assert_eq!(calls[1]["path"], "/rest/api/2/group/user?groupname=qa");
    assert_eq!(calls[1]["body"], json!({"name": "nina"}));
    assert_eq!(doc["done"], true);
    assert_eq!(doc["user"]["groups"], json!(["qa"]));
    validate_against("user-create", &doc);

    let shown = ws.json(&["user", "show", "nina"]);
    assert_eq!(shown["user"]["groups"], json!(["qa"]));
}

#[test]
fn user_create_refuses_a_username_that_exists() {
    let ws = directory_ws(Deployment::DataCenter);
    let (_, calls) = journaled_code(
        &ws,
        &[
            "user",
            "create",
            "--email",
            "j2@corp.example",
            "--name",
            "Jane Two",
            "--username",
            "jane",
        ],
        2,
    );
    assert!(calls.is_empty(), "{calls:?}");
}

#[test]
fn user_create_refuses_a_group_that_does_not_exist() {
    let ws = directory_ws(Deployment::DataCenter);
    let err = ws.json_err(
        &[
            "user",
            "create",
            "--email",
            "nina@corp.example",
            "--name",
            "Nina P",
            "--username",
            "nina",
            "--group",
            "no-such-group",
        ],
        2,
    );
    assert!(
        err["message"].as_str().unwrap().contains("no-such-group"),
        "{err}"
    );
    assert!(!has_user(&ws, "nina"));
}

#[test]
fn user_create_on_cloud_sends_an_invitation() {
    let ws = directory_ws(Deployment::Cloud);
    let (doc, calls) = journaled(&ws, &["user", "create", "--email", "nina@example.com"]);
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(calls[0]["path"], "/rest/api/3/user");
    assert_eq!(
        calls[0]["body"],
        json!({"emailAddress": "nina@example.com", "products": ["jira-software"]})
    );
    assert_eq!(doc["user"]["email"], "nina@example.com");

    for flag in [["--username", "nina"], ["--name", "Nina P"]] {
        let (_, calls) = journaled_code(
            &ws,
            &[
                "user",
                "create",
                "--email",
                "omar2@example.com",
                flag[0],
                flag[1],
            ],
            2,
        );
        assert!(calls.is_empty(), "{flag:?}: {calls:?}");
    }
}

#[test]
fn user_edit_sends_only_what_changed() {
    let ws = directory_ws(Deployment::DataCenter);
    let (doc, calls) = journaled(
        &ws,
        &[
            "user",
            "edit",
            "jane",
            "--name",
            "Jane Doe",
            "--email",
            "jane@corp.example",
        ],
    );
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(calls[0]["method"], "PUT");
    assert_eq!(calls[0]["path"], "/rest/api/2/user?username=jane");
    assert_eq!(calls[0]["body"], json!({"displayName": "Jane Doe"}));
    assert_eq!(doc["changes"].as_array().unwrap().len(), 1);
    assert_eq!(doc["user"]["display_name"], "Jane Doe");
    validate_against("user-update", &doc);
}

#[test]
fn user_edit_with_nothing_to_change_sends_nothing() {
    let ws = directory_ws(Deployment::DataCenter);
    let (doc, calls) = journaled(&ws, &["user", "edit", "jane", "--name", "Jane D"]);
    assert!(calls.is_empty(), "{calls:?}");
    assert_eq!(doc["done"], false);
}

#[test]
fn user_deactivate_asks_first() {
    let ws = directory_ws(Deployment::DataCenter);
    let (_, calls) = journaled_code(&ws, &["user", "deactivate", "jane"], 7);
    assert!(calls.is_empty(), "{calls:?}");

    let (doc, calls) = journaled(&ws, &["user", "deactivate", "jane", "--yes"]);
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(calls[0]["path"], "/rest/api/2/user?username=jane");
    assert_eq!(calls[0]["body"], json!({"active": false}));
    assert_eq!(doc["action"], "deactivate");
    validate_against("user-update", &doc);
    assert_eq!(ws.json(&["user", "show", "jane"])["user"]["active"], false);
}

#[test]
fn user_activate_of_an_active_user_is_a_no_op() {
    let ws = directory_ws(Deployment::DataCenter);
    let (doc, calls) = journaled(&ws, &["user", "activate", "jane"]);
    assert!(calls.is_empty(), "{calls:?}");
    assert_eq!(doc["done"], false);

    let (doc, calls) = journaled(&ws, &["user", "activate", "omar"]);
    assert_eq!(calls[0]["body"], json!({"active": true}), "{calls:?}");
    assert_eq!(doc["user"]["active"], true);
}

#[test]
fn jired_will_not_deactivate_or_remove_its_own_account() {
    let ws = directory_ws(Deployment::DataCenter);
    for verb in ["deactivate", "remove"] {
        let (_, calls) = journaled_code(&ws, &["user", verb, "ilya", "--yes"], 2);
        assert!(calls.is_empty(), "{verb}: {calls:?}");
    }
    let err = ws.json_err(&["user", "remove", "ilya", "--yes"], 2);
    assert!(
        err["message"].as_str().unwrap().contains("signed in as"),
        "{err}"
    );
    assert!(has_user(&ws, "ilya"));
}

#[test]
fn user_remove_deletes_the_user_and_their_memberships() {
    let ws = directory_ws(Deployment::DataCenter);
    let (doc, calls) = journaled(&ws, &["user", "remove", "jane", "--yes"]);
    assert_eq!(calls[0]["method"], "DELETE");
    assert_eq!(calls[0]["path"], "/rest/api/2/user?username=jane");
    assert_eq!(doc["done"], true);
    validate_against("user-delete", &doc);
    assert!(!has_user(&ws, "jane"));
    let dir = directory_on_server(&ws);
    let ops = dir["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["name"] == "dc-ops")
        .unwrap();
    assert_eq!(ops["members"], json!(["ilya"]));
}

#[test]
fn a_change_the_server_accepts_and_ignores_is_exit_10() {
    let ws = directory_ws(Deployment::DataCenter);
    ws.write_fixture(
        "ignored.json",
        &json!(["PUT /rest/api/2/user?username=jane"]),
    );
    let err = ws.json_err(&["user", "edit", "jane", "--name", "Jane Doe"], 10);
    assert_eq!(err["kind"], "unsupported_server", "{err}");
    assert!(
        err["message"].as_str().unwrap().contains("display name"),
        "{err}"
    );
}

#[test]
fn user_edit_on_cloud_is_exit_10_before_any_request() {
    let ws = directory_ws(Deployment::Cloud);
    for args in [
        &["user", "edit", "5b1af9jane", "--name", "Jane Doe", "-n"][..],
        &["user", "deactivate", "5b1af9jane", "-n"][..],
    ] {
        let (_, calls) = journaled_code(&ws, args, 10);
        assert!(calls.is_empty(), "{calls:?}");
    }
    let err = ws.json_err(&["user", "edit", "5b1af9jane", "--name", "J"], 10);
    assert!(
        err["hint"]
            .as_str()
            .unwrap()
            .contains("admin.atlassian.com"),
        "{err}"
    );
}

#[test]
fn groups_lists_every_group_sorted() {
    let ws = directory_ws(Deployment::DataCenter);
    let doc = ws.json(&["groups"]);
    let names: Vec<&str> = doc["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["dc-ops", "jira-administrators", "qa"]);
    assert_eq!(doc["query"], Value::Null);
    validate_against("groups", &doc);
}

#[test]
fn groups_filters_by_text() {
    let ws = directory_ws(Deployment::DataCenter);
    let doc = ws.json(&["groups", "ADMIN"]);
    assert_eq!(
        doc["groups"],
        json!([{"name": "jira-administrators", "id": null}])
    );
    assert_eq!(doc["query"], "ADMIN");
}

#[test]
fn group_show_lists_members_inactive_ones_marked() {
    let ws = directory_ws(Deployment::DataCenter);
    let mut dir = directory_on_server(&ws);
    dir["groups"][0]["members"]
        .as_array_mut()
        .unwrap()
        .push(json!("omar"));
    ws.write_fixture("directory.json", &dir);

    let doc = ws.json(&["group", "show", "DC-OPS"]);
    assert_eq!(doc["group"]["name"], "dc-ops");
    assert_eq!(doc["total"], 3);
    let ids: Vec<&str> = doc["members"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["jane", "ilya", "omar"]);
    validate_against("group", &doc);

    let out = ws.cmd(&["group", "show", "dc-ops"]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("3 members"), "{text}");
    assert!(text.contains("inactive"), "{text}");
}

#[test]
fn group_show_says_how_many_more_there_are() {
    let ws = directory_ws(Deployment::DataCenter);
    let doc = ws.json(&["group", "show", "dc-ops", "--limit", "1"]);
    assert_eq!(doc["members"].as_array().unwrap().len(), 1);
    assert_eq!(doc["total"], 2);
    let out = ws
        .cmd(&["group", "show", "dc-ops", "--limit", "1"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("and 1 more"), "{text}");
}

#[test]
fn group_show_of_no_such_group_is_exit_2() {
    let ws = directory_ws(Deployment::DataCenter);
    let err = ws.json_err(&["group", "show", "nobody"], 2);
    assert!(
        err["hint"]
            .as_str()
            .unwrap()
            .contains("jired groups nobody"),
        "{err}"
    );
}

#[test]
fn group_show_asks_by_group_id() {
    let ws = directory_ws(Deployment::Cloud);
    let doc = ws.json(&["group", "show", "dc-ops"]);
    assert_eq!(doc["group"]["id"], "276f955c-63d7-42c8-9520-92d01dca0625");
    assert_eq!(doc["total"], 2);
    validate_against("group", &doc);
}

#[test]
fn group_create_makes_the_group() {
    let ws = directory_ws(Deployment::DataCenter);
    let (doc, calls) = journaled(&ws, &["group", "create", "release-team"]);
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(calls[0]["method"], "POST");
    assert_eq!(calls[0]["path"], "/rest/api/2/group");
    assert_eq!(calls[0]["body"], json!({"name": "release-team"}));
    assert_eq!(doc["group"]["name"], "release-team");
    validate_against("group-create", &doc);
    assert_eq!(members_of(&ws, "release-team"), json!([]));
}

#[test]
fn group_create_refuses_a_name_that_exists() {
    let ws = directory_ws(Deployment::DataCenter);
    let (_, calls) = journaled_code(&ws, &["group", "create", "QA"], 2);
    assert!(calls.is_empty(), "{calls:?}");
}

#[test]
fn group_delete_asks_and_names_the_member_count() {
    let ws = directory_ws(Deployment::DataCenter);
    let (_, calls) = journaled_code(&ws, &["group", "delete", "qa"], 7);
    assert!(calls.is_empty(), "{calls:?}");

    let (doc, calls) = journaled(&ws, &["group", "delete", "qa", "-n"]);
    assert!(calls.is_empty(), "{calls:?}");
    assert_eq!(doc["requests"][0]["path"], "/rest/api/2/group?groupname=qa");
    assert_eq!(doc["members"], 0);
    validate_against("group-delete", &doc);
    let out = ws.cmd(&["group", "delete", "qa", "-n"]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("DELETE /rest/api/2/group?groupname=qa"),
        "{text}"
    );

    let (doc, _) = journaled(&ws, &["group", "delete", "qa", "--yes"]);
    assert_eq!(doc["done"], true);
    assert_eq!(members_of(&ws, "qa"), Value::Null);
}

#[test]
fn group_delete_with_swap_moves_the_members() {
    let ws = directory_ws(Deployment::DataCenter);
    let (doc, calls) = journaled(&ws, &["group", "delete", "dc-ops", "--swap", "qa", "--yes"]);
    assert_eq!(
        calls[0]["path"],
        "/rest/api/2/group?groupname=dc-ops&swapGroup=qa"
    );
    assert_eq!(doc["swap"]["name"], "qa");
    assert_eq!(members_of(&ws, "qa"), json!(["jane", "ilya"]));

    let (_, calls) = journaled_code(&ws, &["group", "delete", "qa", "--swap", "QA", "--yes"], 2);
    assert!(calls.is_empty(), "{calls:?}");
}

#[test]
fn group_add_skips_who_is_already_in() {
    let ws = directory_ws(Deployment::DataCenter);
    let (doc, calls) = journaled(&ws, &["group", "add", "dc-ops", "jane", "omar"]);
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(calls[0]["path"], "/rest/api/2/group/user?groupname=dc-ops");
    assert_eq!(calls[0]["body"], json!({"name": "omar"}));
    assert_eq!(doc["skipped"][0]["user"]["id"], "jane");
    assert_eq!(doc["skipped"][0]["reason"], "already a member");
    validate_against("group-update", &doc);
    assert_eq!(members_of(&ws, "dc-ops"), json!(["jane", "ilya", "omar"]));

    let (doc, calls) = journaled(&ws, &["group", "add", "dc-ops", "jane"]);
    assert!(calls.is_empty(), "{calls:?}");
    assert_eq!(doc["done"], false);
}

#[test]
fn group_add_refuses_a_user_that_does_not_exist_before_anything_is_sent() {
    let ws = directory_ws(Deployment::DataCenter);
    let (_, calls) = journaled_code(&ws, &["group", "add", "qa", "jane", "nobody"], 2);
    assert!(calls.is_empty(), "{calls:?}");
    assert_eq!(members_of(&ws, "qa"), json!([]));
}

#[test]
fn group_remove_takes_a_member_out() {
    let ws = directory_ws(Deployment::DataCenter);
    let (doc, calls) = journaled(&ws, &["group", "remove", "dc-ops", "jane", "omar"]);
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(calls[0]["method"], "DELETE");
    assert_eq!(
        calls[0]["path"],
        "/rest/api/2/group/user?groupname=dc-ops&username=jane"
    );
    assert_eq!(doc["skipped"][0]["reason"], "not a member");
    assert_eq!(members_of(&ws, "dc-ops"), json!(["ilya"]));
}

#[test]
fn jired_will_not_take_its_own_account_out_of_a_group() {
    let ws = directory_ws(Deployment::DataCenter);
    let (_, calls) = journaled_code(&ws, &["group", "remove", "dc-ops", "jane", "ilya"], 2);
    assert!(calls.is_empty(), "{calls:?}");
    assert_eq!(members_of(&ws, "dc-ops"), json!(["jane", "ilya"]));
}

#[test]
fn a_cloud_group_is_addressed_by_its_id() {
    let ws = directory_ws(Deployment::Cloud);
    let (_, calls) = journaled(&ws, &["group", "add", "qa", "5b1af9jane"]);
    assert_eq!(
        calls[0]["path"],
        "/rest/api/3/group/user?groupId=a1c3e5f7-0b2d-4f6a-8c9e-1d3f5a7b9c0e"
    );
    assert_eq!(calls[0]["body"], json!({"accountId": "5b1af9jane"}));
}

#[test]
fn a_failed_add_says_how_many_were_sent() {
    let ws = directory_ws(Deployment::DataCenter);
    ws.write_fixture(
        "faults.json",
        &json!({"POST /rest/api/2/group/user?groupname=qa":
               {"kind": "network", "message": "connection reset", "after": 1}}),
    );
    let err = ws.json_err(&["group", "add", "qa", "jane", "omar"], 4);
    assert_eq!(err["details"]["sent"], 1, "{err}");
    assert!(err["hint"].as_str().unwrap().contains("1 of 2"), "{err}");
    assert_eq!(members_of(&ws, "qa"), json!(["jane"]));
}

#[test]
fn jired_will_not_delete_a_group_its_own_account_is_in() {
    let ws = directory_ws(Deployment::DataCenter);
    let (_, calls) = journaled_code(&ws, &["group", "delete", "jira-administrators", "--yes"], 2);
    assert!(calls.is_empty(), "{calls:?}");
    let (doc, calls) = journaled(
        &ws,
        &[
            "group",
            "delete",
            "jira-administrators",
            "--swap",
            "dc-ops",
            "--yes",
        ],
    );
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(doc["done"], true);
}
