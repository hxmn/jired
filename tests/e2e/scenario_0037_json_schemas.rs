use crate::sandbox;
use crate::workspace::{repo_root, Ws, ISSUE_FILE};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

#[test]
fn every_json_output_validates_against_its_published_schema() {
    let ws = Ws::new();
    let init = ws.init();
    let pull = ws.json(&["pull"]);
    let status = ws.json(&["status"]);
    let diff = ws.json(&["diff"]);
    let push = ws.json(&["push", "--dry-run"]);
    let sprint = ws.json(&[
        "sprint",
        "create",
        "Sprint 44",
        "--start",
        "2026-09-01",
        "--end",
        "2026-09-15",
    ]);

    for (name, doc) in [
        ("init", &init),
        ("pull", &pull),
        ("status", &status),
        ("diff", &diff),
        ("push", &push),
        ("sprint-create", &sprint),
    ] {
        let schema_text = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("schemas/{name}.json")),
        )
        .unwrap();
        let schema: Value = serde_json::from_str(&schema_text).unwrap();
        let validator = jsonschema::validator_for(&schema).unwrap();
        let errors: Vec<String> = validator.iter_errors(doc).map(|e| e.to_string()).collect();
        assert!(
            errors.is_empty(),
            "jired/{name}/1 violated: {errors:?}\n{doc}"
        );
    }
}

#[test]
fn the_schema_command_lists_and_prints_schemas() {
    let ws = Ws::new();
    let mut cmd = sandbox::jired(&sandbox::process_home());
    let out = cmd.arg("schema").output().unwrap();
    assert!(out.status.success());
    let listing = String::from_utf8_lossy(&out.stdout);
    assert!(listing.contains("frontmatter"));
    assert!(listing.contains("pull"));

    let mut cmd = sandbox::jired(&sandbox::process_home());
    let out = cmd.args(["schema", "pull"]).output().unwrap();
    let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(doc["$id"], "jired/pull/1");
    let _ = ws;
}

#[test]
fn the_frontmatter_of_a_written_file_matches_its_schema() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let text = ws.read(ISSUE_FILE);
    let yaml = text
        .strip_prefix("---\n")
        .and_then(|r| r.split_once("\n---\n"))
        .expect("frontmatter block")
        .0;
    let value: Value = serde_yaml_ng::from_str(yaml).expect("frontmatter is valid YAML");

    let schema: Value = serde_json::from_str(
        &std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("schemas/frontmatter.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let errors: Vec<String> = validator
        .iter_errors(&value)
        .map(|e| e.to_string())
        .collect();
    assert!(
        errors.is_empty(),
        "frontmatter violated its schema: {errors:?}"
    );
}

fn published() -> BTreeSet<String> {
    std::fs::read_dir(repo_root().join("schemas"))
        .unwrap()
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            (p.extension()? == "json").then(|| p.file_stem()?.to_str().map(str::to_string))?
        })
        .collect()
}

#[test]
fn schema_command_lists_exactly_what_is_published() {
    let out = sandbox::jired(&sandbox::process_home())
        .arg("schema")
        .output()
        .unwrap();
    let listed: BTreeSet<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::to_string)
        .collect();
    assert_eq!(listed, published());
}

/// A workspace wired to one deployment's recorded fixtures, and a runner for it.
struct Fixture {
    dir: TempDir,
    fixtures: PathBuf,
    cloud: bool,
}

impl Fixture {
    fn of(deployment: &str) -> Self {
        let dir = TempDir::new().unwrap();
        let fixtures = dir.path().join(".fixtures");
        std::fs::create_dir_all(&fixtures).unwrap();
        for entry in std::fs::read_dir(repo_root().join("tests/fixtures").join(deployment))
            .unwrap()
            .flatten()
        {
            std::fs::copy(entry.path(), fixtures.join(entry.file_name())).unwrap();
        }
        Self {
            dir,
            fixtures,
            cloud: deployment == "cloud",
        }
    }

    fn run(&self, args: &[&str]) -> Option<Value> {
        serde_json::from_slice(&self.output(args).stdout).ok()
    }

    /// The structured error a failing command leaves on stderr.
    fn error(&self, args: &[&str]) -> Value {
        let out = self.output(args);
        assert!(
            !out.status.success(),
            "`jired {}` succeeded",
            args.join(" ")
        );
        serde_json::from_slice(&out.stderr).unwrap_or_else(|e| {
            panic!(
                "stderr of `jired {}` is not JSON: {e}\n{}",
                args.join(" "),
                String::from_utf8_lossy(&out.stderr)
            )
        })
    }

    fn output(&self, args: &[&str]) -> std::process::Output {
        let mut cmd = sandbox::jired(&sandbox::process_home());
        cmd.current_dir(self.dir.path())
            .env("JIRED_FIXTURES", &self.fixtures)
            .env("JIRED_NO_KEYRING", "1")
            .env("JIRED_SECRET_KEY", "passphrase")
            .env("JIRED_TOKEN", "token");
        if self.cloud {
            cmd.env("JIRED_URL", "https://fixture.invalid")
                .env("JIRED_EMAIL", "ilya@example.invalid")
                .env("JIRED_PROJECT", "PROJ");
        } else {
            cmd.env("JIRED_URL", "https://jira.corp.example/jira")
                .env("JIRED_AUTH", "pat")
                .env("JIRED_PROJECT", "DC");
        }
        cmd.args(args)
            .args(["--json", "--no-input", "--yes"])
            .output()
            .unwrap()
    }
}

/// Check one command's document against the schema it tagged itself with.
fn check(doc: &Value, args: &[&str]) {
    let tag = doc["schema"]
        .as_str()
        .unwrap_or_else(|| panic!("`jired {}` output has no schema tag", args.join(" ")));
    let name = tag
        .strip_prefix("jired/")
        .and_then(|t| t.strip_suffix("/1"))
        .unwrap_or_else(|| panic!("malformed schema tag {tag}"));

    let schema: Value = serde_json::from_str(
        &std::fs::read_to_string(repo_root().join(format!("schemas/{name}.json")))
            .unwrap_or_else(|_| panic!("no schema published for {tag}")),
    )
    .unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let errors: Vec<String> = validator.iter_errors(doc).map(|e| e.to_string()).collect();
    assert!(
        errors.is_empty(),
        "`jired {}` violated {tag}: {errors:?}\n{doc:#}",
        args.join(" ")
    );
}

/// Drive a workspace through the commands and check each document.
#[test]
fn command_output_matches_its_published_schema() {
    let ws = Fixture::of("cloud");
    let run = |args: &[&str]| ws.run(args);

    let scenarios: Vec<Vec<&str>> = vec![
        vec!["init", "--no-pull"],
        vec!["pull"],
        vec!["status"],
        vec!["diff"],
        vec!["whoami"],
        vec!["projects"],
        vec!["boards"],
        vec!["config", "list", "--all"],
        vec!["config", "get", "workspace.project"],
        vec!["fetch"],
        vec!["log", "PROJ-142"],
        vec!["log"],
        vec!["search", "--jql", "project = PROJ"],
        vec!["open", "PROJ-142", "--print"],
        vec!["comment", "PROJ-142", "-m", "note"],
        vec!["logwork", "PROJ-142", "30m", "-m", "triage"],
        vec!["report", "time"],
        vec!["transition", "PROJ-142", "--list"],
        vec!["assign", "PROJ-142", "--me"],
        vec!["parent", "PROJ-143", "--to", "PROJ-150"],
        vec!["create", "--summary", "New thing"],
        vec!["attachments", "list"],
        vec!["attachments", "pull", "--max-size", "1"],
        vec!["attachments", "pull", "PROJ-142", "--dry-run"],
        vec!["attachments", "prune", "--all", "--dry-run"],
        vec!["push", "--dry-run"],
        vec!["resolve", "--list"],
        vec!["reset", "--dry-run"],
        vec!["clean", "--dry-run"],
        vec!["doctor", "--regroup"],
        vec!["init-agents"],
        vec!["list"],
        vec!["sprints"],
        // One running sprint per board, so 42 closes before 43 starts (SPEC-0017).
        vec!["sprint", "close", "Sprint 42"],
        vec!["sprint", "start", "Sprint 43"],
        vec!["sprint", "edit", "Sprint 43", "--goal", "Ship SSO."],
        vec!["releases", "--all"],
        vec!["release", "create", "2.6.0", "--issues", "PROJ-142"],
        vec!["release", "edit", "2.6.0", "--release-date", "2026-11-30"],
        vec!["release", "ship", "2.4.0", "--move-unfixed-to", "2.6.0"],
        vec!["release", "archive", "2.3.0"],
        vec!["filters"],
        vec!["filter", "show", "Ready for review"],
        vec![
            "filter",
            "create",
            "Bugs in review",
            "--jql",
            "project = PROJ AND type = Bug",
            "--share",
            "project:PROJ",
        ],
        vec!["filter", "create", "Draft", "--jql", "project = PROJ", "-n"],
        vec!["filter", "edit", "Bugs in review", "--no-favourite", "-n"],
        vec!["filter", "edit", "id:10500", "--description", "Stand-up"],
        vec!["filter", "share", "id:10500", "--add", "authenticated"],
        vec!["filter", "run", "id:10500"],
        vec!["filter", "delete", "id:10500"],
        vec!["issue-types"],
        vec!["issue-types", "--for-project", "PROJ"],
        vec!["statuses"],
        vec!["statuses", "--for-project", "PROJ"],
        vec!["priorities"],
        vec!["resolutions"],
        vec!["link-types"],
        // A parked warning must not break the schema of `status` (ADR-0062).
        vec!["status", "--insecure"],
        // No `--global`: Windows without its environment has no such path (SPEC-0018).
        vec!["config", "path"],
    ];

    let mut checked = 0;
    for args in scenarios {
        let Some(doc) = run(&args) else {
            panic!("`jired {}` produced no JSON", args.join(" "));
        };
        check(&doc, &args);
        checked += 1;
    }
    assert!(checked >= 20, "only {checked} documents were checked");

    for args in [
        vec!["show", "PROJ-999", "--insecure"],
        vec!["pull", "--nonsense"],
        vec!["schema", "no-such-schema"],
    ] {
        check(&ws.error(&args), &args);
    }
}

/// The documents only a Data Center server produces.
///
/// `fetch-spec` is one of them: Cloud describes none of its REST modules, so
/// running it against the Cloud fixtures would exercise the refusal and leave
/// the document itself unchecked.
#[test]
fn data_center_output_matches_its_published_schema() {
    let ws = Fixture::of("datacenter");
    let out = ws.dir.path().join("specs");

    for args in [
        vec!["init", "--no-pull"],
        vec!["fetch-spec", "--output", out.to_str().unwrap()],
        vec!["filters", "--mine"],
        vec![
            "filter",
            "create",
            "Bugs",
            "--jql",
            "project = DC",
            "--share",
            "group:jira-users",
        ],
        vec!["filter", "share", "Bugs", "--remove", "group:jira-users"],
        vec!["issue-types", "--for-project", "DC"],
        vec!["statuses", "--for-project", "DC"],
        vec!["priorities"],
        vec!["resolutions"],
    ] {
        let Some(doc) = ws.run(&args) else {
            panic!("`jired {}` produced no JSON", args.join(" "));
        };
        check(&doc, &args);
    }
}
