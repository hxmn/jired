use crate::workspace::{Deployment, Ws};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

impl Ws {
    /// A workspace set up with `init --attachless`, not yet pulled.
    fn attachless(deployment: Deployment) -> Self {
        let ws = Ws::of(deployment);
        ws.json(&["init", "--no-pull", "--attachless"]);
        ws
    }

    /// The issue's attachment folder, which an attachless pull never makes.
    fn attachment_folder(&self) -> PathBuf {
        let stem = self.issue_file().strip_suffix(".md").unwrap();
        self.path().join(format!(".{stem}"))
    }

    /// Serve no attachment bodies at all, so that any download is a failure
    /// the pull reports.
    fn serve_no_attachments(&self) {
        std::fs::remove_dir_all(self.fixtures.join("attachments")).unwrap();
    }
}

/// Whether a push would upload anything for the workspace as it stands.
fn plans_an_upload(ws: &Ws) -> bool {
    ws.json(&["push", "--dry-run"])["results"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|r| r["ops"].as_array().cloned().unwrap_or_default())
        .any(|o| o["kind"] == "upload_attachment")
}

/// Every `.jiredstub` under the workspace, wherever it is.
fn stubs_under(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return found;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() && !path.ends_with(".fixtures") {
            found.extend(stubs_under(&path));
        } else if path.to_string_lossy().ends_with(".jiredstub") {
            found.push(path);
        }
    }
    found
}

#[test]
fn a_large_attachment_becomes_a_stub_until_asked_for() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let folder = ws.path().join(".PROJ-0142. Fix login flow");
    let name = ws.deployment.attachment();
    let stub = folder.join(format!("{name}.jiredstub"));

    assert!(stub.is_file(), "a 2.1 MiB file must not download eagerly");
    assert!(!folder.join(name).exists());

    let meta: Value = serde_json::from_str(&std::fs::read_to_string(&stub).unwrap()).unwrap();
    assert_eq!(meta["filename"], name);
    assert_eq!(meta["size"], 2_200_000u64);
    assert!(meta["note"].as_str().unwrap().contains("attachments pull"));

    let listed = ws.json(&["attachments", "list"]);
    let entry = &listed["attachments"][0];
    assert_eq!(entry["filename"], name);
    assert_eq!(entry["downloaded"], false);
}

#[test]
fn attachments_pull_replaces_the_stub_with_real_content() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let folder = ws.path().join(".PROJ-0142. Fix login flow");
    let name = ws.deployment.attachment();

    let report = ws.json(&["attachments", "pull"]);
    assert_eq!(report["downloaded"][0]["filename"], name);

    assert!(folder.join(name).is_file());
    assert_eq!(
        std::fs::metadata(folder.join(name)).unwrap().len(),
        2_200_000
    );
    assert!(
        !folder.join(format!("{name}.jiredstub")).exists(),
        "the stub must go once the content is there"
    );
    assert_eq!(
        ws.json(&["attachments", "list"])["attachments"][0]["downloaded"],
        true
    );
}

#[test]
fn attachments_pull_honours_max_size() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let report = ws.json(&["attachments", "pull", "--max-size", "1024"]);
    assert_eq!(report["downloaded"], json!([]));
    assert_eq!(report["skipped"][0]["filename"], ws.deployment.attachment());
}

#[test]
fn a_small_attachment_is_downloaded_eagerly_on_pull() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["pull"]);

    let folder = ws.path().join(".DC-0077. Rotate the LDAP bind credential");
    assert!(
        folder.join("ldap-audit.log").is_file(),
        "a 47 KiB file is under the default auto-download threshold"
    );
    assert!(!folder.join("ldap-audit.log.jiredstub").exists());
}

/// The copy jired downloaded is not a file the user dropped in: when Jira
/// deletes the attachment, the copy goes with it, and nothing is sent back.
#[test]
fn an_attachment_deleted_in_jira_is_not_uploaded_back() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["pull"]);
    let folder = ws.path().join(".DC-0077. Rotate the LDAP bind credential");
    assert!(folder.join("ldap-audit.log").is_file());

    ws.mutate_remote("DC-77", |i| i["fields"]["attachment"] = json!([]));
    ws.json(&["fetch"]);
    assert!(!plans_an_upload(&ws), "planned between fetch and pull");

    ws.json(&["pull"]);
    assert!(!folder.join("ldap-audit.log").exists());
    assert_eq!(ws.json(&["status"])["dirty"], json!([]));
    assert!(!plans_an_upload(&ws));
}

/// A downloaded copy the user has since changed is theirs: when the server
/// drops the original, the changed file stays and is offered for upload.
#[test]
fn a_changed_copy_of_a_deleted_attachment_is_kept_and_offered() {
    let ws = Ws::of(Deployment::DataCenter);
    ws.init();
    ws.json(&["pull"]);
    let copy = ws
        .path()
        .join(".DC-0077. Rotate the LDAP bind credential/ldap-audit.log");
    std::fs::write(&copy, b"annotated by hand").unwrap();

    ws.mutate_remote("DC-77", |i| i["fields"]["attachment"] = json!([]));
    ws.json(&["pull"]);
    assert_eq!(std::fs::read(&copy).unwrap(), b"annotated by hand");
    assert!(plans_an_upload(&ws));
}

/// A stub stands for something on the server; once the server stops listing
/// it, it stands for nothing.
#[test]
fn the_stub_of_a_deleted_attachment_goes() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let folder = ws.path().join(".PROJ-0142. Fix login flow");
    let stub = folder.join(format!("{}.jiredstub", ws.deployment.attachment()));
    assert!(stub.is_file());

    ws.mutate_remote("PROJ-142", |i| i["fields"]["attachment"] = json!([]));
    ws.json(&["pull"]);
    assert!(!stub.exists());
    assert!(
        !folder.exists(),
        "a folder of nothing but stubs goes with them"
    );
}

/// A file jired uploaded is a copy of what the server has, as a download is.
#[test]
fn an_uploaded_file_deleted_in_jira_is_not_uploaded_again() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let source = ws.path().join("evidence.txt");
    std::fs::write(&source, b"captured during the incident").unwrap();
    ws.json(&["attach", "PROJ-142", source.to_str().unwrap(), "--push"]);
    assert!(!plans_an_upload(&ws));

    ws.mutate_remote("PROJ-142", |i| {
        let kept: Vec<Value> = i["fields"]["attachment"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|a| a["filename"] != "evidence.txt")
            .cloned()
            .collect();
        i["fields"]["attachment"] = json!(kept);
    });
    ws.json(&["pull"]);
    assert!(!ws
        .path()
        .join(".PROJ-0142. Fix login flow/evidence.txt")
        .exists());
    assert!(!plans_an_upload(&ws));
}

#[test]
fn init_writes_the_attachment_mode_into_the_config() {
    let ws = Ws::new();
    ws.init();
    let config = ws.read(".jired/config.toml");
    let (_, section) = config.split_once("[attachments]").expect("[attachments]");
    assert!(section.contains("mode = \"lazy\""), "{config}");

    let ws = Ws::attachless(Deployment::Cloud);
    assert!(ws
        .read(".jired/config.toml")
        .contains("mode = \"attachless\""));
    let got = ws.json(&["config", "get", "attachments.mode"]);
    assert_eq!(got["value"], "attachless");
    assert_eq!(got["source"], "local-config");
}

#[test]
fn an_unknown_attachment_mode_is_refused_naming_both() {
    let ws = Ws::new();
    ws.init();
    let err = ws.json_err(&["config", "set", "attachments.mode", "nope"], 2);
    let text = err.to_string();
    assert!(
        text.contains("lazy") && text.contains("attachless"),
        "{err}"
    );
}

#[test]
fn an_attachless_pull_fetches_nothing_and_writes_no_folder() {
    for deployment in [Deployment::Cloud, Deployment::DataCenter] {
        let ws = Ws::attachless(deployment);
        ws.serve_no_attachments();
        let report = ws.json(&["pull"]);
        assert!(
            report["warnings"]
                .as_array()
                .is_none_or(|w| w.iter().all(|w| !w.to_string().contains("download"))),
            "a download was tried: {report}"
        );
        assert!(!ws.attachment_folder().exists(), "{deployment:?}");
        assert!(stubs_under(ws.path()).is_empty(), "{deployment:?}");
        let text = ws.read(ws.issue_file());
        let (_, section) = text.split_once("## Attachments").unwrap();
        assert!(
            section.contains(ws.deployment.attachment()) && section.contains("KiB")
                || section.contains("MiB"),
            "{section}"
        );
    }
}

/// The file is rendered from the issue alone, so which mode wrote it does not
/// show, and switching the mode leaves every issue clean.
#[test]
fn the_mode_does_not_change_the_issue_files() {
    let lazy = Ws::new();
    lazy.init();
    lazy.json(&["pull"]);
    let attachless = Ws::attachless(Deployment::Cloud);
    attachless.json(&["pull"]);

    let issue_files = |ws: &Ws| -> Vec<(String, String)> {
        let mut files: Vec<(String, String)> = std::fs::read_dir(ws.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.strip_suffix(".md").is_some() && !n.starts_with(['C', 'A']))
            .map(|n| (n.clone(), ws.read(&n)))
            .collect();
        files.sort();
        files
    };
    let (a, b) = (issue_files(&lazy), issue_files(&attachless));
    assert_ne!(a, [] as [(std::string::String, std::string::String); 0]);
    assert_eq!(a.len(), b.len());
    for ((name, left), (_, right)) in a.iter().zip(&b) {
        let strip = |t: &str| {
            t.lines()
                .filter(|l| !l.trim_start().starts_with("fetched_at"))
                .collect::<Vec<_>>()
                .join("\n")
        };
        assert_eq!(
            strip(left),
            strip(right),
            "{name} differs between the modes"
        );
    }

    for mode in ["lazy", "attachless"] {
        attachless.json(&["config", "set", "attachments.mode", mode]);
        assert_eq!(attachless.json(&["status"])["dirty"], json!([]));
    }
}

#[test]
fn attachments_list_says_offline_what_a_stub_said() {
    let ws = Ws::attachless(Deployment::Cloud);
    ws.json(&["pull"]);
    std::fs::remove_dir_all(&ws.fixtures).unwrap();

    let listed = ws.json(&["attachments", "list", "PROJ-142"]);
    let entry = &listed["attachments"][0];
    assert_eq!(entry["filename"], ws.deployment.attachment());
    assert_eq!(entry["size"], 2_200_000);
    assert!(entry["id"].is_string());
    assert!(entry["mime"].is_string(), "{entry}");
    assert!(entry["author"].is_string(), "{entry}");
    assert!(entry["created"].as_str().unwrap().ends_with('Z'), "{entry}");
    assert_eq!(entry["downloaded"], false);
    assert!(entry["file"].is_null());
}

#[test]
fn a_bare_attachments_pull_is_refused_when_attachless() {
    let ws = Ws::attachless(Deployment::Cloud);
    ws.json(&["pull"]);
    let err = ws.json_err(&["attachments", "pull"], 2);
    assert!(err.to_string().contains("--all"), "{err}");
    assert!(!ws.attachment_folder().exists());

    let all = ws.json(&["attachments", "pull", "--all", "--dry-run"]);
    assert_eq!(all["downloaded"][0]["filename"], ws.deployment.attachment());
}

#[test]
fn one_attachment_is_fetched_by_name_and_only_when_asked() {
    let ws = Ws::attachless(Deployment::Cloud);
    ws.json(&["pull"]);
    let name = ws.deployment.attachment();

    let dry = ws.json(&[
        "attachments",
        "pull",
        "PROJ-142",
        "--name",
        name,
        "--dry-run",
    ]);
    assert_eq!(dry["dry_run"], true);
    assert_eq!(dry["downloaded"][0]["size"], 2_200_000);
    assert!(!ws.attachment_folder().exists(), "a dry run fetched");

    let err = ws.json_err(
        &["attachments", "pull", "PROJ-142", "--name", "nope.txt"],
        2,
    );
    assert!(
        err.to_string().contains(name),
        "the error lists what there is: {err}"
    );
    assert!(
        !ws.attachment_folder().exists(),
        "a refused pull made the folder"
    );

    let got = ws.json(&["attachments", "pull", "PROJ-142", "--name", name]);
    let file = got["downloaded"][0]["file"].as_str().unwrap().to_string();
    assert_eq!(
        std::fs::metadata(ws.path().join(&file)).unwrap().len(),
        2_200_000
    );
    let entries: Vec<_> = std::fs::read_dir(ws.attachment_folder())
        .unwrap()
        .flatten()
        .collect();
    assert_eq!(entries.len(), 1, "exactly the one file, no stub");

    let listed = ws.json(&["attachments", "list", "PROJ-142"]);
    assert_eq!(listed["attachments"][0]["downloaded"], true);
    assert_eq!(listed["attachments"][0]["file"], file.as_str());

    let again = ws.json(&["attachments", "pull", "PROJ-142", "--name", name]);
    assert_eq!(again["downloaded"], json!([]));
    assert_eq!(ws.json(&["status"])["dirty"], json!([]));
}

#[test]
fn an_attachless_workspace_uploads_as_any_other() {
    for deployment in [Deployment::Cloud, Deployment::DataCenter] {
        let ws = Ws::attachless(deployment);
        ws.json(&["pull"]);
        let key = ws.deployment.key();
        let source = ws.path().join("notes.txt");
        std::fs::write(&source, b"written offline").unwrap();

        ws.json(&["attach", key, source.to_str().unwrap()]);
        assert!(ws.json(&["status"])["dirty"]
            .to_string()
            .contains("attachments"));
        let pushed = ws.json(&["push"]);
        assert!(pushed["results"][0]["ops"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["kind"] == "upload_attachment" && o["status"] == "done"));

        let entries: Vec<String> = std::fs::read_dir(ws.attachment_folder())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries, ["notes.txt"], "{deployment:?}");
        let listed = ws.json(&["attachments", "list", key]);
        for entry in listed["attachments"].as_array().unwrap() {
            assert_eq!(
                entry["downloaded"],
                entry["filename"] == "notes.txt",
                "{entry}"
            );
        }

        ws.mutate_remote(key, |i| i["fields"]["labels"] = json!(["moved"]));
        ws.json(&["pull"]);
        assert!(stubs_under(ws.path()).is_empty(), "{deployment:?}");
        assert!(!plans_an_upload(&ws));
    }
}

/// A workspace that changes mode is brought into line by `doctor`, which
/// writes or removes stubs and never touches content.
#[test]
fn doctor_brings_the_folders_into_line_with_the_mode() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let folder = ws.attachment_folder();
    let stub = folder.join(format!("{}.jiredstub", ws.deployment.attachment()));
    let source = ws.path().join("evidence.txt");
    std::fs::write(&source, b"captured during the incident").unwrap();
    ws.json(&["attach", "PROJ-142", source.to_str().unwrap(), "--push"]);
    assert!(stub.is_file());

    let attachments_check = |report: &Value| {
        report["checks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["name"] == "attachments")
            .cloned()
            .expect("an attachments check")
    };

    ws.json(&["config", "set", "attachments.mode", "attachless"]);
    let dry = ws.json(&["doctor", "--dry-run"]);
    assert_eq!(attachments_check(&dry)["status"], "would_fix");
    assert!(stub.is_file(), "a dry run removed the stub");

    let fixed = ws.json(&["doctor", "-y"]);
    assert_eq!(attachments_check(&fixed)["status"], "fixed");
    assert!(!stub.exists());
    assert!(
        folder.join("evidence.txt").is_file(),
        "content is not doctor's"
    );
    let again = ws.json(&["doctor", "-y"]);
    let check = attachments_check(&again);
    assert_eq!(check["status"], "ok");
    assert!(
        check["detail"].as_str().unwrap().contains("prune"),
        "{check}"
    );

    ws.json(&["config", "set", "attachments.mode", "lazy"]);
    ws.json(&["doctor", "-y"]);
    assert!(stub.is_file(), "the stub comes back in lazy mode");
}

/// `prune` removes a file only when it is, byte for byte, what the server
/// has; everything else stays, with the reason.
#[test]
fn prune_frees_only_what_the_server_certainly_has() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    let folder = ws.attachment_folder();
    let name = ws.deployment.attachment();
    ws.json(&["attachments", "pull", "PROJ-142"]);
    let original = std::fs::read(folder.join(name)).unwrap();

    let source = ws.path().join("evidence.txt");
    std::fs::write(&source, b"captured during the incident").unwrap();
    ws.json(&["attach", "PROJ-142", source.to_str().unwrap(), "--push"]);
    std::fs::write(folder.join("evidence.txt"), b"edited since").unwrap();
    std::fs::write(folder.join("staged.txt"), b"not sent yet").unwrap();

    ws.json_err(&["attachments", "prune"], 2);
    let refused = ws.cmd(&["attachments", "prune", "--all"]).output().unwrap();
    assert_eq!(
        refused.status.code(),
        Some(7),
        "non-interactive needs --yes"
    );

    let dry = ws.json(&["attachments", "prune", "--all", "--dry-run"]);
    assert_eq!(dry["removed"][0]["filename"], name);
    assert!(folder.join(name).is_file());

    let done = ws.json(&["attachments", "prune", "--all", "-y"]);
    assert_eq!(done["removed"].as_array().unwrap().len(), 1);
    assert_eq!(done["freed"], 2_200_000);
    let reasons: Vec<(String, String)> = done["kept"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| {
            (
                k["filename"].as_str().unwrap().to_string(),
                k["reason"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert!(reasons.contains(&("evidence.txt".into(), "changed locally".into())));
    assert!(reasons.contains(&("staged.txt".into(), "staged".into())));
    assert!(!folder.join(name).exists());
    assert!(folder.join(format!("{name}.jiredstub")).is_file());
    assert!(folder.join("evidence.txt").is_file() && folder.join("staged.txt").is_file());

    ws.json(&["attachments", "pull", "PROJ-142", "--name", name]);
    assert_eq!(std::fs::read(folder.join(name)).unwrap(), original);
}

#[test]
fn attach_stages_a_file_that_push_uploads() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let source = ws.path().join("evidence.txt");
    std::fs::write(&source, b"captured during the incident").unwrap();

    let report = ws.json(&["attach", "PROJ-142", source.to_str().unwrap()]);
    assert_eq!(report["staged"][0], "evidence.txt");
    assert!(ws
        .path()
        .join(".PROJ-0142. Fix login flow/evidence.txt")
        .is_file());

    let dry = ws.json(&["push", "--dry-run"]);
    let ops = dry["results"][0]["ops"].as_array().unwrap();
    let upload = ops
        .iter()
        .find(|o| o["kind"] == "upload_attachment")
        .expect("an upload was planned");
    assert_eq!(upload["request"]["body"]["filename"], "evidence.txt");

    let push = ws.json(&["push"]);
    let ops = push["results"][0]["ops"].as_array().unwrap();
    assert!(ops
        .iter()
        .any(|o| o["kind"] == "upload_attachment" && o["status"] == "done"));
}

#[test]
fn an_oversized_attachment_is_refused_before_anything_is_copied() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);

    let source = ws.path().join("huge.bin");
    std::fs::write(&source, vec![0u8; 4096]).unwrap();

    let out = ws
        .cmd(&["attach", "PROJ-142", source.to_str().unwrap(), "--json"])
        .env("JIRED_ATTACH_MAX_UPLOAD", "1024")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));

    let err: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(err["details"]["size"], 4096);
    assert_eq!(err["details"]["limit"], 1024);
    assert!(
        !ws.path()
            .join(".PROJ-0142. Fix login flow/huge.bin")
            .exists(),
        "nothing should have been copied"
    );
}

#[test]
fn a_staged_attachment_makes_the_issue_dirty() {
    let ws = Ws::new();
    ws.init();
    ws.json(&["pull"]);
    assert_eq!(ws.json(&["status"])["dirty"], json!([]));

    let source = ws.path().join("note.txt");
    std::fs::write(&source, b"evidence").unwrap();
    ws.json(&["attach", "PROJ-142", source.to_str().unwrap()]);

    let status = ws.json(&["status"]);
    let dirty = &status["dirty"][0];
    assert_eq!(dirty["key"], "PROJ-142");
    assert!(dirty["fields"]
        .as_array()
        .unwrap()
        .contains(&Value::from("attachments")));

    ws.json(&["push"]);
    assert_eq!(ws.json(&["status"])["dirty"], json!([]));
}
