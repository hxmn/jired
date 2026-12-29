use crate::workspace::{journaled, Deployment, Ws, ISSUE_FILE};
use serde_json::{json, Value};

/// The field report's case: `links:` is editable and now has calls behind it.
/// An added line becomes `POST /issueLink`, a removed one `DELETE
/// /issueLink/{id}`, and the sides follow Jira's backwards convention — the
/// issue that "is blocked by" another stands at the *outward* end, because the
/// inward issue is the one that bears the type's outward description.
#[test]
fn a_link_edit_becomes_its_own_calls_on_push() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let text = ws
        .read(ISSUE_FILE)
        .replace("- blocks: PROJ-150", "- is blocked by: PROJ-143");
    ws.write(ISSUE_FILE, &text);

    let dry = ws.json(&["push", "--dry-run"]);
    let ops = dry["results"][0]["ops"].as_array().unwrap().clone();
    let create = ops
        .iter()
        .find(|o| o["kind"] == "create_link")
        .expect("a create_link op");
    assert_eq!(create["request"]["method"], "POST");
    assert_eq!(create["request"]["path"], "/issueLink");
    assert_eq!(create["request"]["body"]["type"]["name"], "Blocks");
    assert_eq!(create["request"]["body"]["inwardIssue"]["key"], "PROJ-143");
    assert_eq!(create["request"]["body"]["outwardIssue"]["key"], "PROJ-142");
    let delete = ops
        .iter()
        .find(|o| o["kind"] == "delete_link")
        .expect("a delete_link op");
    assert_eq!(delete["request"]["path"], "/issueLink/10500");

    let push = ws.json(&["push"]);
    assert_eq!(push["results"][0]["ok"], true, "{push}");

    let after = ws.read(ISSUE_FILE);
    assert!(after.contains("is blocked by: PROJ-143"), "{after}");
    assert!(!after.contains("blocks: PROJ-150"), "{after}");
    let status = ws.json(&["status"]);
    assert!(status["dirty"].as_array().unwrap().is_empty(), "{status}");
}

/// The field report's data loss, step for step. `A blocks B` changes B on the
/// server, so B used to be refused as stale in the same push; the merging pull
/// that followed kept B's own new link and dropped the inverse one, and the
/// next push of B deleted `is blocked by: A` from the server. Now the push
/// takes B's inverse link in before B's turn, and both go out together.
#[test]
fn a_chain_of_links_goes_out_in_one_push_and_deletes_nothing() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let a = "PROJ-0143. Add integration test.md";
    let b = "PROJ-0150. Rotate IdP certificate.md";
    ws.write(
        a,
        &ws.read(a)
            .replace("links: []", "links:\n- blocks: PROJ-150"),
    );
    ws.write(
        b,
        &ws.read(b)
            .replace("links: []", "links:\n- relates to: PROJ-142"),
    );

    let push = ws.json(&["push", "PROJ-143", "PROJ-150"]);
    assert_eq!(push["summary"]["failed"], 0, "{push}");
    assert!(push["stale"].as_array().unwrap().is_empty(), "{push}");
    let kinds: Vec<&str> = push["results"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|r| r["ops"].as_array().unwrap())
        .map(|o| o["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["create_link", "create_link"], "{push}");

    let b_now = ws.read(b);
    assert!(b_now.contains("- is blocked by: PROJ-143"), "{b_now}");
    assert!(b_now.contains("- relates to: PROJ-142"), "{b_now}");
    let status = ws.json(&["status"]);
    assert!(status["dirty"].as_array().unwrap().is_empty(), "{status}");
}

/// The other half of the same report: a link the server gained while the file
/// gained a different one is not a conflict, under any strategy, and the push
/// after the pull sends the new link and deletes nothing.
#[test]
fn a_pull_keeps_links_added_on_both_sides() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let b = "PROJ-0150. Rotate IdP certificate.md";
    ws.write(
        b,
        &ws.read(b)
            .replace("links: []", "links:\n- relates to: PROJ-142"),
    );
    ws.mutate_remote("PROJ-150", |issue| {
        issue["fields"]["issuelinks"] = serde_json::json!([{
            "id": "10777",
            "type": {"id": "10000", "name": "Blocks", "inward": "is blocked by", "outward": "blocks"},
            "inwardIssue": {"key": "PROJ-143"},
        }]);
    });

    let pull = ws.json(&["pull", "--strategy", "merge"]);
    assert!(pull["conflicts"].as_array().unwrap().is_empty(), "{pull}");
    let text = ws.read(b);
    assert!(text.contains("- is blocked by: PROJ-143"), "{text}");
    assert!(text.contains("- relates to: PROJ-142"), "{text}");

    let dry = ws.json(&["push", "--dry-run", "PROJ-150"]);
    let kinds: Vec<&str> = dry["results"][0]["ops"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["create_link"], "{dry}");
}

/// A direction the instance does not define is refused while nothing has been
/// sent: exit 2, in the plan, the hint naming the directions it does offer —
/// the spelling is per instance, not a fixed vocabulary.
#[test]
fn an_unknown_link_direction_is_refused_at_plan_time() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let text = ws
        .read(ISSUE_FILE)
        .replace("- blocks: PROJ-150", "- depends on: PROJ-143");
    ws.write(ISSUE_FILE, &text);

    let dry = ws.json_code(&["push", "--dry-run"], 2);
    let result = &dry["results"][0];
    assert_eq!(result["ok"], false);
    assert!(
        result["error"].as_str().unwrap().contains("depends on"),
        "{dry}"
    );
    assert!(
        result["hint"].as_str().unwrap().contains("is blocked by"),
        "{dry}"
    );

    ws.json_code(&["push"], 2);
    let status = ws.json(&["status"]);
    assert_eq!(status["dirty"].as_array().unwrap().len(), 1, "{status}");
    assert!(ws.read(ISSUE_FILE).contains("- depends on: PROJ-143"));
}

/// The live case from the field report: an issue created with `is blocked by`
/// lines was created and the links never followed. They are follow-ups the
/// create call cannot carry — planned before it so `--dry-run` shows them,
/// aimed at the key the create hands back.
#[test]
fn a_new_issue_pushes_its_links_after_the_create() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let report = ws.json(&["create", "--summary", "Wire the audit log"]);
    let file = report["file"].as_str().unwrap().to_string();
    let text = ws.read(&file).replace(
        "links: []",
        "links:\n- is blocked by: PROJ-143\n- relates to: PROJ-150",
    );
    ws.write(&file, &text);

    let dry = ws.json(&["push", "--dry-run"]);
    let kinds: Vec<&str> = dry["results"][0]["ops"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["create_issue", "create_link", "create_link"]);

    let push = ws.json(&["push"]);
    let result = &push["results"][0];
    assert_eq!(result["ok"], true, "{push}");
    let new_key = result["new_key"].as_str().unwrap();
    let number = new_key.rsplit('-').next().unwrap();
    let created = ws.read(&format!("PROJ-{number:0>4}. Wire the audit log.md"));
    assert!(created.contains("is blocked by: PROJ-143"), "{created}");
    assert!(created.contains("relates to: PROJ-150"), "{created}");
}

/// `jired link` writes the `links:` line an agent used to write with a
/// script, spelled the instance's way and checked against the link types the
/// last fetch listed; `jired unlink` takes it back out. Both stage like
/// `label` does, and say so.
#[test]
fn link_and_unlink_stage_the_lines_push_sends() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let file = "PROJ-0143. Add integration test.md";

    let staged = ws.json(&["link", "PROJ-143", "Blocks", "PROJ-150"]);
    assert_eq!(staged["schema"], "jired/link/1");
    assert_eq!(staged["staged"], true, "{staged}");
    assert_eq!(staged["next"], "jired push PROJ-143");
    assert!(
        ws.read(file).contains("- blocks: PROJ-150"),
        "{}",
        ws.read(file)
    );
    let again = ws.json(&["link", "PROJ-143", "blocks", "PROJ-150"]);
    assert_eq!(again["issues"][0]["changed"], false);

    let err = ws.json_err(&["link", "PROJ-143", "depends", "on", "PROJ-150"], 2);
    assert!(
        err["hint"].as_str().unwrap().contains("is blocked by"),
        "{err}"
    );
    ws.json_err(&["link", "PROJ-143", "blocks", "PROJ-143"], 2);

    let (pushed, calls) = journaled(&ws, &["push", "PROJ-143", "--verify"]);
    assert_eq!(pushed["summary"]["failed"], 0, "{pushed}");
    assert_eq!(pushed["verify"], serde_json::json!([]), "{pushed}");
    assert!(calls.iter().any(|c| c["path"] == "/issueLink"), "{calls:?}");

    let unlinked = ws.json(&["unlink", "PROJ-143", "PROJ-150", "--push"]);
    assert_eq!(unlinked["staged"], false, "{unlinked}");
    let ops = &unlinked["push"]["results"][0]["ops"];
    assert_eq!(ops[0]["kind"], "delete_link", "{unlinked}");
    assert!(!ws.read(file).contains("PROJ-150"), "{}", ws.read(file));
}

/// A web link is a `links:` line like any other — `- web: URL "title"` —
/// read from the server's remote-link resource and written back through it.
#[test]
fn web_links_round_trip_through_links() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let file = "PROJ-0143. Add integration test.md";
    let url = "https://wiki.example/display/TSK/Release+1.0.0";

    ws.json(&["link", "PROJ-143", "--web", url, "--title", "Release 1.0.0"]);
    let line = format!("- web: {url} \"Release 1.0.0\"");
    assert!(ws.read(file).contains(&line), "{}", ws.read(file));

    let (pushed, calls) = journaled(&ws, &["push", "--verify"]);
    assert_eq!(pushed["verify"], serde_json::json!([]), "{pushed}");
    let create = calls
        .iter()
        .find(|c| c["path"] == "/issue/PROJ-143/remotelink")
        .expect("the web link was created");
    assert_eq!(create["body"]["object"]["url"], url);
    assert_eq!(create["body"]["object"]["title"], "Release 1.0.0");
    assert!(ws.read(file).contains(&line), "{}", ws.read(file));
    assert_eq!(ws.json(&["status"])["dirty"], json!([]));

    ws.mutate_remote("PROJ-150", |issue| {
        issue["_fixture_remotelinks"] = serde_json::json!([
            {"id": 501, "object": {"url": "https://ci.example/run/7", "title": "CI run"}}
        ]);
    });
    ws.json(&["pull"]);
    let other = ws.read("PROJ-0150. Rotate IdP certificate.md");
    assert!(
        other.contains("- web: https://ci.example/run/7 \"CI run\""),
        "{other}"
    );

    let removed = ws.json(&[
        "unlink",
        "PROJ-150",
        "--web",
        "https://ci.example/run/7",
        "--push",
    ]);
    let op = &removed["push"]["results"][0]["ops"][0];
    assert_eq!(op["kind"], "delete_remote_link", "{removed}");
    assert_eq!(op["status"], "done", "{removed}");
    let other = ws.read("PROJ-0150. Rotate IdP certificate.md");
    assert!(!other.contains("ci.example"), "{other}");
}

/// The field report's last task, small: release tasks created with a label, a
/// Fix Version and a sprint, chained by `blocks` links, the first carrying the
/// release page — all with jired, and checked against the server afterwards.
#[test]
fn linked_release_tasks_are_created_and_verified_with_jired_alone() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let mut keys = Vec::new();
    for summary in ["Freeze 2.5.0", "Tag 2.5.0", "Announce 2.5.0"] {
        let created = ws.json(&[
            "create",
            "--summary",
            summary,
            "--labels",
            "release",
            "--set",
            "fix_versions=2.5.0",
            "--sprint",
            "Sprint 43",
            "--push",
            "--verify",
        ]);
        assert_eq!(
            created["push"]["verify"],
            serde_json::json!([]),
            "{created}"
        );
        keys.push(created["new_key"].as_str().unwrap().to_string());
    }
    ws.json(&["link", &keys[0], "blocks", &keys[1]]);
    ws.json(&["link", &keys[1], "blocks", &keys[2]]);
    ws.json(&[
        "link",
        &keys[0],
        "--web",
        "https://wiki.example/release-2.5.0",
        "--title",
        "Release 2.5.0",
    ]);

    let pushed = ws.json(&["push", "--verify"]);
    assert_eq!(pushed["summary"]["failed"], 0, "{pushed}");
    assert!(pushed["stale"].as_array().unwrap().is_empty(), "{pushed}");
    assert_eq!(pushed["verify"], serde_json::json!([]), "{pushed}");

    let middle = ws.json(&["show", &keys[1]]);
    let links = middle["frontmatter"]["links"].to_string();
    assert!(
        links.contains(&format!("\"is blocked by\":\"{}\"", keys[0])),
        "{links}"
    );
    assert!(
        links.contains(&format!("\"blocks\":\"{}\"", keys[2])),
        "{links}"
    );
    assert_eq!(ws.json(&["status"])["dirty"], json!([]));
}

/// A chain written from its far end — `B is blocked by A` in B's file — makes
/// its inverse on an issue the push has already sent. `--verify` held each
/// issue to exactly the links its file had, called that inverse a failure, and
/// exited 10 on a push that had done everything asked.
#[test]
fn verify_does_not_count_a_link_another_issue_made_as_a_failure() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    // This edit sends PROJ-143 before PROJ-150's link reaches it (ADR-0045).
    ws.json(&["label", "add", "release", "PROJ-143"]);
    ws.json(&["link", "PROJ-150", "is blocked by", "PROJ-143"]);

    let pushed = ws.json(&["push", "--verify"]);
    assert_eq!(pushed["summary"]["failed"], 0, "{pushed}");
    assert_eq!(pushed["verify"], serde_json::json!([]), "{pushed}");
    let a = ws.read("PROJ-0143. Add integration test.md");
    assert!(a.contains("- blocks: PROJ-150"), "{a}");
}

/// The same on Data Center, whose remote-link routes are the ones its own
/// description declares (`tests/dc_spec_contract.rs` holds them to it).
#[test]
fn web_links_go_out_on_data_center_too() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["pull"]);
    ws.json(&["link", "DC-77", "--web", "https://wiki.corp.example/x"]);
    let (pushed, calls) = journaled(&ws, &["push", "--verify"]);
    assert_eq!(pushed["verify"], serde_json::json!([]), "{pushed}");
    let create = calls
        .iter()
        .find(|c| c["path"] == "/issue/DC-77/remotelink")
        .expect("the web link was created");
    // Jira needs a title, so the URL stands in for a missing one (SPEC-0013).
    assert_eq!(
        create["body"]["object"]["title"],
        "https://wiki.corp.example/x"
    );
    let text = ws.read(ws.issue_file());
    assert!(
        text.contains("- web: https://wiki.corp.example/x\n"),
        "{text}"
    );
}

/// Unlinking a link that was only ever staged puts the file back to what the
/// server has. That is not a change waiting for push, and saying "staged"
/// about it sent a reader looking for one.
#[test]
fn undoing_a_staged_link_is_not_reported_as_staged() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let linked = ws.json(&["link", "PROJ-142", "is blocked by", "PROJ-143"]);
    assert_eq!(linked["staged"], true, "{linked}");
    let undone = ws.json(&["unlink", "PROJ-142", "is blocked by", "PROJ-143"]);
    assert_eq!(undone["staged"], false, "{undone}");
    assert_eq!(undone["next"], Value::Null, "{undone}");
    assert_eq!(undone["issues"][0]["differs"], false, "{undone}");
}
