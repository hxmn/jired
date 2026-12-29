use crate::sandbox;
use crate::workspace::repo_root;
use std::path::Path;
use tempfile::TempDir;

/// The token is passed to a full workflow; it must appear in no output.
#[test]
fn no_command_output_or_config_contains_the_token() {
    const TOKEN: &str = "leak-canary-token-value";
    let dir = TempDir::new().unwrap();
    let fixtures = dir.path().join(".fixtures");
    std::fs::create_dir_all(&fixtures).unwrap();
    for entry in std::fs::read_dir(repo_root().join("tests/fixtures/cloud"))
        .unwrap()
        .flatten()
    {
        std::fs::copy(entry.path(), fixtures.join(entry.file_name())).unwrap();
    }

    let run = |args: &[&str]| -> String {
        let out = sandbox::jired(&sandbox::process_home())
            .current_dir(dir.path())
            .env("JIRED_FIXTURES", &fixtures)
            .env("JIRED_NO_KEYRING", "1")
            .env("JIRED_SECRET_KEY", "passphrase")
            .env("JIRED_URL", "https://fixture.invalid")
            .env("JIRED_EMAIL", "ilya@example.invalid")
            .env("JIRED_TOKEN", TOKEN)
            .env("JIRED_PROJECT", "PROJ")
            .env("JIRED_LOG", "trace")
            .args(args)
            .arg("--no-input")
            .output()
            .unwrap();
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    };

    let mut output = String::new();
    output.push_str(&run(&["init", "--no-pull", "--json"]));
    output.push_str(&run(&["pull", "--json"]));
    output.push_str(&run(&["status", "--json"]));
    output.push_str(&run(&["whoami", "--json"]));
    output.push_str(&run(&["config", "list", "--all", "--json"]));
    output.push_str(&run(&["diff", "--json"]));
    output.push_str(&run(&["push", "--dry-run", "--json"]));

    assert!(
        !output.contains(TOKEN),
        "a credential reached command output:\n{output}"
    );

    let config = std::fs::read_to_string(dir.path().join(".jired/config.toml")).unwrap();
    assert!(!config.contains(TOKEN), "credential in config.toml");

    for name in ["CLAUDE.md", "AGENTS.md", ".gitignore"] {
        let text = std::fs::read_to_string(dir.path().join(name)).unwrap();
        assert!(!text.contains(TOKEN), "credential in {name}");
    }

    let session = std::fs::read(dir.path().join(".jired/session.db")).unwrap();
    assert!(
        !contains(&session, TOKEN.as_bytes()),
        "credential stored verbatim in session.db"
    );
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

/// Disabling certificate verification has to be conspicuous every time, not
/// once at setup: a workspace configured with `--insecure` months ago is still
/// insecure today.
#[test]
fn insecure_tls_warns_on_every_run() {
    let dir = TempDir::new().unwrap();
    let out = sandbox::jired(&sandbox::process_home())
        .current_dir(dir.path())
        .args(["status", "--insecure", "--no-input"])
        .output()
        .unwrap();

    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("TLS certificate verification is disabled"),
        "expected a warning, got: {stderr}"
    );
    assert!(stderr.contains("--insecure"), "{stderr}");
}

/// The credential file must not be readable by anyone else, and jired must fix
/// it rather than trusting whatever mode it finds.
#[cfg(unix)]
#[test]
fn the_session_database_is_private() {
    use std::os::unix::fs::PermissionsExt;

    let dir = TempDir::new().unwrap();
    let fixtures = dir.path().join(".fixtures");
    std::fs::create_dir_all(&fixtures).unwrap();
    for entry in std::fs::read_dir(repo_root().join("tests/fixtures/cloud"))
        .unwrap()
        .flatten()
    {
        std::fs::copy(entry.path(), fixtures.join(entry.file_name())).unwrap();
    }

    let run = |args: &[&str]| {
        sandbox::jired(&sandbox::process_home())
            .current_dir(dir.path())
            .env("JIRED_FIXTURES", &fixtures)
            .env("JIRED_NO_KEYRING", "1")
            .env("JIRED_SECRET_KEY", "passphrase")
            .env("JIRED_URL", "https://fixture.invalid")
            .env("JIRED_EMAIL", "ilya@example.invalid")
            .env("JIRED_TOKEN", "token")
            .env("JIRED_PROJECT", "PROJ")
            .args(args)
            .args(["--json", "--no-input"])
            .output()
            .unwrap()
    };
    assert!(run(&["init", "--no-pull"]).status.success());

    let session = dir.path().join(".jired/session.db");
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(
        mode(&session),
        0o600,
        "session.db must not be group readable"
    );
    assert_eq!(mode(&dir.path().join(".jired")), 0o700);

    std::fs::set_permissions(&session, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(run(&["whoami"]).status.success());
    assert_eq!(mode(&session), 0o600, "a loosened mode must be repaired");
}
