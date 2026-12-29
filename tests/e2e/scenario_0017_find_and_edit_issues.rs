use crate::workspace::{Deployment, Ws, ISSUE_FILE};
use serde_json::Value;

/// `push --dry-run --show-body` prints the wire text a push would send, so
/// what Jira will make of the file's Markdown can be read without a JSON
/// filter.
#[test]
fn show_body_prints_the_wire_text() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["pull"]);
    let file = ws.issue_file();
    let text = ws
        .read(file)
        .replace(
            "for the rollback plan.",
            "for the rollback plan.\n\nKeep +this+ literal.",
        )
        .replace("## Comments", "## Comments\n\n### [new]\n\nOn **it**.\n");
    ws.write(file, &text);

    let out = ws
        .cmd(&["push", "--dry-run", "--show-body"])
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("DC-77 description"), "{stdout}");
    assert!(stdout.contains("│ Keep \\+this\\+ literal."), "{stdout}");
    assert!(stdout.contains("│ h3. Steps"), "{stdout}");
    assert!(stdout.contains("DC-77 comment"), "{stdout}");
    assert!(stdout.contains("│ On *it*."), "{stdout}");
    assert!(stdout.contains("nothing was sent"), "{stdout}");
}

/// The picker's sort and filter are settings like any other, which is what
/// lets them be persisted at all — and what makes a typo in one a message.
#[test]
fn the_issue_picker_settings_round_trip_and_reject_nonsense() {
    let ws = Ws::new();
    ws.init();

    ws.json(&["config", "set", "ui.issues.sort", "priority:asc"]);
    assert_eq!(
        ws.json(&["config", "get", "ui.issues.sort"])["value"],
        "priority:asc"
    );
    ws.json(&["config", "set", "ui.issues.filter", "category:done"]);
    assert_eq!(
        ws.json(&["config", "get", "ui.issues.filter"])["value"],
        "category:done"
    );

    ws.json(&["config", "set", "ui.issues.sort", "updated"]);
    assert_eq!(
        ws.json(&["config", "get", "ui.issues.sort"])["value"],
        "updated:desc"
    );

    for (key, value) in [
        ("ui.issues.sort", "sideways"),
        ("ui.issues.sort", "key:diagonally"),
        ("ui.issues.filter", "category:nonesuch"),
        ("ui.issues.filter", "colour:blue"),
    ] {
        let err = ws.json_err(&["config", "set", key, value], 2);
        assert_eq!(err["kind"], "usage", "`{value}` was accepted for {key}");
        assert_eq!(err["details"]["value"], value);
    }
}

/// How many, in one request: no issues come back, only the server's total.
#[test]
fn search_count_prints_the_total_alone() {
    let ws = Ws::new();
    ws.init();

    let doc = ws.json(&["search", "project = PROJ", "--count"]);
    assert_eq!(doc["schema"], "jired/search-count/1");
    assert_eq!(doc["total"], 3);
    assert!(doc.get("issues").is_none(), "{doc}");

    let out = ws
        .cmd(&["search", "project = PROJ", "--count"])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "3\n");
}

/// Every row carries what the next question needs, so checking a type or a
/// parent is not a second lookup per issue; `--columns` prints any of it the
/// way `list --columns` does, tab-separated into a pipe.
#[test]
fn search_rows_carry_type_parent_sprint_and_versions() {
    let ws = Ws::new();
    ws.init();

    let doc = ws.json(&["search", "project = PROJ"]);
    let issues = doc["issues"].as_array().unwrap();
    let story = issues.iter().find(|i| i["key"] == "PROJ-142").unwrap();
    assert_eq!(story["type"], "Story");
    assert_eq!(story["sprint"], serde_json::json!(["Sprint 42"]));
    assert_eq!(story["fix_versions"], serde_json::json!(["2.4.0"]));
    assert_eq!(story["labels"], serde_json::json!(["auth", "backend"]));
    let sub = issues.iter().find(|i| i["key"] == "PROJ-143").unwrap();
    assert_eq!(sub["parent"], "PROJ-142", "{sub}");

    let out = ws
        .cmd(&[
            "search",
            "project = PROJ",
            "--columns",
            "key,type,parent,sprint",
        ])
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("PROJ-142\tStory\t\tSprint 42\n"), "{text:?}");
    assert!(
        text.contains("PROJ-143\tSub-task\tPROJ-142\t\n"),
        "{text:?}"
    );

    let keys = ws
        .cmd(&["search", "project = PROJ", "--keys"])
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8(keys.stdout).unwrap(),
        "PROJ-142\nPROJ-143\nPROJ-150\n"
    );

    let two = ws.json(&["search", "project = PROJ", "--limit", "2"]);
    assert_eq!(two["issues"].as_array().unwrap().len(), 2);
    assert_eq!(two["total"], 3);
}

/// A status is coloured by the category the server files it under, so an
/// instance that renamed its workflow still reads correctly.
#[test]
fn a_status_is_coloured_by_its_category() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let out = ws
        .cmd(&["search", "--jql", "project = PROJ", "--color", "always"])
        .output()
        .expect("run");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("\u{1b}[33mIn Progress"), "{text}");
    assert!(text.contains("\u{1b}[2mTo Do"), "{text}");
}

/// The form needs a terminal. Without one the command has to say so rather
/// than half-work, because there is no flags-only path to fall back to.
#[test]
fn edit_without_a_terminal_says_what_to_use_instead() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let err = ws.json_err(&["edit", "PROJ-142"], 7);
    assert_eq!(err["kind"], "missing_value");
    assert!(err["hint"].as_str().unwrap().contains("comment"), "{err}");
}

#[test]
fn editing_an_issue_the_workspace_does_not_have_is_a_usage_error() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let err = ws.json_err(&["edit", "PROJ-999"], 2);
    assert_eq!(err["kind"], "usage");
    assert_eq!(err["details"]["issue"], "PROJ-999");
}

/// With no issue named the command searches, which also needs a terminal.
#[test]
fn edit_with_nothing_named_and_no_terminal_says_to_name_one() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let err = ws.json_err(&["edit"], 7);
    assert_eq!(err["kind"], "missing_value");
    assert!(err["hint"].as_str().unwrap().contains("PROJ-142"), "{err}");
}

/// A locally created issue's key is lowercase hex, and the file name is the
/// thing tab-completion produces: both have to reach the same issue.
#[test]
fn an_issue_is_found_by_key_in_any_case_or_by_its_file_name() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let created = ws.json(&[
        "create",
        "--summary",
        "[CARE] Забота о сотрудниках",
        "--type",
        "Task",
    ]);
    let key = created["key"].as_str().unwrap().to_string();
    let file = created["file"].as_str().unwrap().to_string();
    assert!(key.starts_with("NEW-"), "{key}");

    // `edit` finds the issue before it needs a terminal, so exit 7 proves it (ADR-0047).
    for spelling in [
        key.clone(),
        key.to_uppercase(),
        file.clone(),
        format!("./{file}"),
    ] {
        let err = ws.json_err(&["edit", &spelling], 7);
        assert_eq!(
            err["details"]["issue"], key,
            "`{spelling}` did not resolve to {key}"
        );
    }

    let commented = ws.json(&["comment", &key.to_uppercase(), "-m", "works"]);
    assert_eq!(commented["key"], key);
}

/// The URL is built from the stored server and the key, however the key was
/// spelled; nothing is launched when the answer is going into a pipeline.
#[test]
fn open_prints_the_browse_url_for_any_spelling_of_the_key() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    for spelling in ["PROJ-142", "proj-142", ISSUE_FILE] {
        let doc = ws.json(&["open", spelling, "--print"]);
        assert_eq!(doc["key"], "PROJ-142");
        assert_eq!(doc["url"], "https://fixture.invalid/browse/PROJ-142");
        assert_eq!(doc["launched"], false, "{doc}");
    }
}

/// With no key the command searches, which needs a terminal to draw the list
/// on. Without one it says what to type instead of half-working.
#[test]
fn open_with_nothing_named_and_no_terminal_says_to_name_one() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let err = ws.json_err(&["open"], 7);
    assert_eq!(err["kind"], "missing_value");
    assert!(err["hint"].as_str().unwrap().contains("PROJ-142"), "{err}");
}

/// Labelling six issues used to mean a script that rewrote `labels:` in the
/// YAML — the caller parsing jired's own file format, which breaks the first
/// time the format moves.
#[test]
fn label_add_and_remove_touch_one_label_and_leave_the_rest() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let out = ws.json(&["label", "add", "regular", "PROJ-142", "PROJ-150"]);
    assert_eq!(out["schema"], "jired/label/1");
    assert_eq!(out["operation"], "add");
    assert_eq!(out["labels"][0], "regular");
    assert_eq!(out["issues"].as_array().unwrap().len(), 2);

    let text = ws.read(ISSUE_FILE);
    assert!(text.contains("- auth"), "{text}");
    assert!(text.contains("- regular"), "{text}");

    let again = ws.json(&["label", "add", "regular", "PROJ-142"]);
    assert_eq!(again["issues"][0]["changed"], false);

    let off = ws.json(&["label", "remove", "regular", "PROJ-142"]);
    assert_eq!(off["issues"][0]["changed"], true);
    let text = ws.read(ISSUE_FILE);
    assert!(!text.contains("- regular"), "{text}");
    assert!(text.contains("- auth"), "the others are untouched:\n{text}");
}

/// `set` replaces the lot, and the change goes out as an ordinary field update.
#[test]
fn label_set_replaces_every_label_and_pushes() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let out = ws.json(&["label", "set", "a,b", "PROJ-142", "--push"]);
    assert_eq!(out["operation"], "set");
    assert_eq!(out["pushed"], true);
    let op = &out["push"]["results"][0]["ops"][0];
    assert_eq!(op["kind"], "update_fields");
    assert_eq!(op["status"], "done");
    let text = ws.read(ISSUE_FILE);
    assert!(text.contains("- a\n- b"), "{text}");
    assert!(!text.contains("- auth"), "set replaces:\n{text}");
}

/// A label with a space in it is a list somebody separated the wrong way, and
/// sending it would make a label nobody meant.
#[test]
fn a_label_with_a_space_is_refused() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let err = ws.json_err(&["label", "add", "two words", "PROJ-142"], 2);
    assert!(
        err["message"].as_str().unwrap().contains("no spaces"),
        "{err}"
    );
    let err = ws.json_err(&["label", "add", "a,b", "PROJ-142"], 2);
    assert!(
        err["message"]
            .as_str()
            .unwrap()
            .contains("one label at a time"),
        "{err}"
    );
}

/// The general form: any editable field, on any number of issues, without
/// anybody outside jired writing YAML.
#[test]
fn set_writes_any_editable_field_across_issues() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let out = ws.json(&[
        "set", "--field", "priority", "--value", "Low", "PROJ-142", "PROJ-150",
    ]);
    assert_eq!(out["schema"], "jired/set/1");
    assert_eq!(out["field"], "priority");
    assert_eq!(out["issues"].as_array().unwrap().len(), 2);
    assert!(ws.read(ISSUE_FILE).contains("priority: Low"));

    ws.json(&[
        "set",
        "--field",
        "components",
        "--value",
        "Auth,API",
        "PROJ-142",
    ]);
    let text = ws.read(ISSUE_FILE);
    assert!(text.contains("- Auth"), "{text}");
    assert!(text.contains("- API"), "{text}");
    ws.json(&["set", "--field", "story_points", "--value", "8", "PROJ-142"]);
    assert!(ws.read(ISSUE_FILE).contains("story_points: 8"));

    let again = ws.json(&["set", "--field", "priority", "--value", "Low", "PROJ-142"]);
    assert_eq!(again["issues"][0]["changed"], false);

    ws.json(&["set", "--field", "priority", "--value", "", "PROJ-142"]);
    assert!(!ws.read(ISSUE_FILE).contains("priority:"));

    let push = ws.json(&["push", "--dry-run"]);
    let sent = &push["results"][0]["ops"][0]["request"]["body"]["fields"];
    assert_eq!(sent["priority"], Value::Null, "{sent}");
}

/// A field nobody can write is a mistake about the command, not about one of
/// the issues — so it is refused before any file is touched.
#[test]
fn set_refuses_a_field_it_cannot_write_before_editing_anything() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let before = ws.read(ISSUE_FILE);

    let err = ws.json_err(
        &["set", "--field", "nonsense", "--value", "x", "PROJ-142"],
        2,
    );
    assert!(
        err["hint"].as_str().unwrap().contains("customfield_"),
        "{err}"
    );

    let err = ws.json_err(
        &["set", "--field", "key", "--value", "PROJ-1", "PROJ-142"],
        2,
    );
    assert!(
        err["message"]
            .as_str()
            .unwrap()
            .contains("identifies the issue"),
        "{err}"
    );

    let err = ws.json_err(
        &[
            "set",
            "--field",
            "story_points",
            "--value",
            "many",
            "PROJ-142",
        ],
        2,
    );
    assert!(
        err["message"].as_str().unwrap().contains("not a number"),
        "{err}"
    );

    assert_eq!(ws.read(ISSUE_FILE), before, "nothing was written");
}

/// The other half of any bulk edit: choosing what to edit. Without it the
/// choice was `grep -l '^summary:.*\[ALL\]' *.md` — a regex over jired's file
/// format, which is what the format exists to spare people.
#[test]
fn list_selects_issues_from_the_working_copy() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let all = ws.json(&["list"]);
    assert_eq!(all["schema"], "jired/list/1");
    let total = all["count"].as_u64().unwrap();
    assert!(total >= 2, "{all}");
    let file = all["issues"][0]["file"].as_str().unwrap();
    assert!(file.strip_suffix(".md").is_some(), "{file}");

    let some = ws.json(&["list", "--summary-contains", "login"]);
    assert_eq!(some["count"], 1);
    assert_eq!(some["issues"][0]["key"], "PROJ-142");

    assert_eq!(ws.json(&["list", "--status", "In Progress"])["count"], 1);
    assert_eq!(ws.json(&["list", "--status", "In"])["count"], 0);
    assert_eq!(ws.json(&["list", "--label", "auth"])["count"], 1);
    assert_eq!(ws.json(&["list", "--sprint", "Sprint 42"])["count"], 1);

    let none = ws.json(&["list", "--label", "auth", "--status", "Done"]);
    assert_eq!(none["count"], 0);
}

/// `sprint` in the JSON is the whole history the file carries, not the last of
/// it: the difference between the two is what splits carry-over from new work,
/// and answering that used to mean parsing the `.md` files instead.
#[test]
fn list_reports_the_sprint_history_the_file_carries() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let text = ws
        .read(ISSUE_FILE)
        .replace("sprint: Sprint 42", "sprint:\n- Sprint 41\n- Sprint 42");
    ws.write(ISSUE_FILE, &text);

    let listed = ws.json(&["list", "--sprint", "Sprint 42"]);
    assert_eq!(listed["count"], 1);
    assert_eq!(
        listed["issues"][0]["sprint"],
        serde_json::json!(["Sprint 41", "Sprint 42"])
    );
    let backlog = ws.json(&["list", "--summary-contains", "IdP"]);
    assert_eq!(backlog["issues"][0]["sprint"], serde_json::json!([]));

    let out = ws
        .cmd(&["list", "--columns", "key,sprint", "--sprint", "Sprint 42"])
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "PROJ-142\tSprint 42"
    );
}

/// "Everything in this sprint that isn't finished yet" had no expression:
/// `--status` named one status, and naming the negation by hand breaks the day
/// a workflow gains a status. The category is Jira's own three-way reading of
/// any workflow, and `--not-status` is the exact-name complement.
#[test]
fn list_selects_by_category_and_by_negated_status() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let open = ws.json(&["list", "--category", "indeterminate"]);
    assert_eq!(open["count"], 1, "{open}");
    assert_eq!(open["issues"][0]["key"], "PROJ-142");
    assert_eq!(ws.json(&["list", "--category", "new"])["count"], 2);
    assert_eq!(ws.json(&["list", "--category", "done"])["count"], 0);

    let either = ws.json(&["list", "--status", "To Do", "--status", "In Progress"]);
    assert_eq!(either["count"], 3, "{either}");
    let not_started = ws.json(&["list", "--not-status", "In Progress"]);
    assert_eq!(not_started["count"], 2, "{not_started}");

    let out = ws
        .cmd(&["list", "--category", "unfinished"])
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(2),
        "clap rejects an unknown category"
    );
}

/// `--keys` exists to be piped into the commands that take issues.
#[test]
fn list_keys_pipes_into_the_commands_that_edit() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let out = ws
        .cmd(&["list", "--keys", "--label", "auth"])
        .output()
        .unwrap();
    let keys: Vec<String> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect();
    assert_eq!(keys, ["PROJ-142"], "nothing but the keys, one per line");

    let mut args = vec!["label", "add", "picked"];
    args.extend(keys.iter().map(String::as_str));
    let labelled = ws.json(&args);
    assert_eq!(labelled["issues"][0]["key"], "PROJ-142");
    assert!(ws.read(ISSUE_FILE).contains("- picked"));
}

/// The default line is key, status and summary, which cannot answer "which of
/// these are Tasks, and who has them" on an instance whose type names differ by
/// a prefix. That question was being answered by piping `--json` through a
/// parser; `--columns` answers it with `cut`.
#[test]
fn list_columns_pick_the_fields_and_tab_separate_them_off_a_terminal() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let out = ws
        .cmd(&["list", "--columns", "key,type,assignee", "--label", "auth"])
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    let fields: Vec<&str> = text.trim_end().split('\t').collect();
    assert_eq!(fields[0], "PROJ-142", "{text:?}");
    assert_eq!(
        fields[1],
        ws.json(&["list", "--label", "auth"])["issues"][0]["type"]
    );
    assert_eq!(fields[2], "Ilya A", "{text:?}");

    let only = ws
        .cmd(&["list", "--columns", "status,key", "--label", "auth"])
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8(only.stdout).unwrap().trim_end(),
        "In Progress\tPROJ-142"
    );

    let bad = ws.cmd(&["list", "--columns", "asignee"]).output().unwrap();
    assert_eq!(bad.status.code(), Some(2));
    let both = ws
        .cmd(&["list", "--keys", "--columns", "key"])
        .output()
        .unwrap();
    assert_eq!(both.status.code(), Some(2));
}

/// An unset field is not written into the file, so "is it empty, or does this
/// instance not have it?" was answerable only from `sqlite3 .jired/state.db`.
#[test]
fn show_answers_from_the_snapshot_including_the_raw_payload() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let out = ws.json(&["show", "PROJ-142"]);
    assert_eq!(out["schema"], "jired/show/1");
    assert_eq!(out["key"], "PROJ-142");
    assert_eq!(out["source"], "file");
    assert_eq!(out["frontmatter"]["summary"], "Fix login flow");

    let raw = ws.json(&["show", "PROJ-142", "--raw"]);
    assert!(
        raw["raw"]["fields"].as_object().unwrap().len() > 5,
        "the whole payload: {raw}"
    );
}

/// Reading the description and comments of several issues took a loop over
/// `show --path` and a text filter over each file. `show` takes several
/// issues and prints only the sections asked for.
#[test]
fn show_prints_chosen_sections_of_several_issues() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["pull"]);

    let out = ws
        .cmd(&[
            "show",
            "DC-77",
            "DC-79",
            "--section",
            "comments,description",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    let (first, second) = stdout.split_at(stdout.find("DC-79").expect("both issues"));
    assert!(first.contains("DC-77"), "{stdout}");
    let (d, c) = (first.find("## Description"), first.find("## Comments"));
    assert!(d.is_some() && c.is_some() && d < c, "{stdout}");
    assert!(first.contains("### Steps"), "{stdout}");
    assert!(!first.contains("priority"), "{stdout}");
    assert!(second.contains("connector.yaml"), "{stdout}");

    let doc = ws.json(&["show", "DC-77", "DC-79", "--section", "description"]);
    let issues = doc["issues"].as_array().unwrap();
    assert_eq!(issues.len(), 2);
    assert_eq!(issues[0]["key"], "DC-77");
    assert!(issues[1]["sections"]["description"]
        .as_str()
        .unwrap()
        .contains("connector.yaml"));

    assert_eq!(ws.json(&["show", "DC-77"])["key"], "DC-77");

    let err = ws.json_err(&["show", "DC-77", "--section", "body"], 2);
    assert!(err["hint"].as_str().unwrap().contains("comments"), "{err}");
}

/// The field report: `ls TSK-710*.md` found nothing, because files are named
/// `TSK-0710. …`. `--path` prints the file, from the key however it is padded.
#[test]
fn show_path_names_the_file_whatever_the_key_looks_like() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    for spelling in ["PROJ-142", "proj-142", "PROJ-0142"] {
        let out = ws.cmd(&["show", spelling, "--path"]).output().unwrap();
        assert!(out.status.success(), "{spelling}");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout).trim_end(),
            ISSUE_FILE,
            "{spelling}"
        );
    }
    let doc = ws.json(&["show", "PROJ-142", "--path"]);
    assert_eq!(doc["file"], ISSUE_FILE);
    assert_eq!(ws.json(&["show", "PROJ-142"])["file"], ISSUE_FILE);

    std::fs::remove_file(ws.path().join(ISSUE_FILE)).unwrap();
    let err = ws.json_err(&["show", "PROJ-142", "--path"], 2);
    assert!(
        err["message"].as_str().unwrap().contains("no file"),
        "{err}"
    );
    assert_eq!(ws.json(&["show", "PROJ-142"])["file"], Value::Null);
    ws.json_err(&["show", "PROJ-999", "--path"], 2);
}

/// The field report: a person's id came out of `grep -rhoE` over the files,
/// and a renamed person came out twice. `users` is one row per id, under the
/// newest name, with the mention to paste.
#[test]
fn users_lists_one_entry_per_person_under_their_newest_name() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let all = ws.json(&["users"]);
    assert_eq!(all["schema"], "jired/users/1");
    let ilya = all["users"]
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["account_id"] == "5b10a2ilya")
        .expect("the assignee is known");
    assert_eq!(ilya["display_name"], "Ilya A");
    assert_eq!(ilya["mention"], "@[Ilya A](5b10a2ilya)");

    ws.mutate_remote("PROJ-150", |issue| {
        issue["fields"]["assignee"] = serde_json::json!({
            "accountId": "5b1af9jane", "displayName": "Jane Doe-Smith"
        });
    });
    ws.json(&["pull"]);
    let jane = ws.json(&["users", "jane d"]);
    assert_eq!(jane["count"], 1, "{jane}");
    let jane = &jane["users"][0];
    assert_eq!(jane["display_name"], "Jane Doe-Smith");
    assert_eq!(jane["mention"], "@[Jane Doe-Smith](5b1af9jane)");
    assert_eq!(jane["also_known_as"][0], "Jane D");

    assert_eq!(ws.json(&["users", "nobody-here"])["count"], 0);
}

/// Working out what `customfield_10015` is meant reading `field_meta` out of
/// the private state database.
#[test]
fn fields_names_what_the_instance_calls_its_fields() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let out = ws.json(&["fields"]);
    assert_eq!(out["schema"], "jired/fields/1");
    assert!(out["count"].as_u64().unwrap() > 0, "{out}");

    let story = ws.json(&["fields", "story"]);
    let ids: Vec<&str> = story["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["id"].as_str().unwrap())
        .collect();
    assert!(ids.contains(&"customfield_10016"), "{story}");
    assert_eq!(story["fields"][0]["name"], "Story Points");

    let custom = ws.json(&["fields", "--custom"]);
    assert!(custom["fields"]
        .as_array()
        .unwrap()
        .iter()
        .all(|f| f["id"].as_str().unwrap().starts_with("customfield_")));
}

/// Issues are files, so a path has to work wherever a key does — that is what
/// makes shell completion, `xargs` and editor integration possible.
#[test]
fn an_issue_can_be_named_by_its_file_as_well_as_its_key() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let by_path = ws.json(&["comment", ISSUE_FILE, "-m", "from a path"]);
    assert_eq!(by_path["key"], "PROJ-142");

    let nested = format!("./sprints/Sprint 42/{ISSUE_FILE}");
    let by_nested_path = ws.json(&["log", &nested]);
    assert_eq!(by_nested_path["key"], "PROJ-142");
}

/// `--all` was declared, parsed, and silently ignored.
#[test]
fn status_all_lists_unchanged_issues() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let plain = ws.json(&["status"]);
    assert!(plain.get("unchanged").is_none() || plain["unchanged"].as_array().unwrap().is_empty());

    let all = ws.json(&["status", "--all"]);
    let unchanged = all["unchanged"].as_array().expect("--all lists unchanged");
    assert!(!unchanged.is_empty(), "{all}");
    assert!(unchanged.iter().any(|u| u["key"] == "PROJ-142"), "{all}");
}
