//! What every test that runs the binary shares: an environment of its own.
//!
//! The binary reads the user's config and keeps credentials in the user's
//! config directory, and both were the developer's own: a `creds.storage`
//! set globally sent fixture credentials into the real credentials file, and
//! an exported `JIRED_*` setting changed what the tests saw. CI never
//! noticed, because its runner has no config. So the environment is cleared,
//! and every variable a config or data directory is found by points into a
//! directory of the test's own.

use assert_cmd::Command;
use std::path::{Path, PathBuf};

/// What a process needs to start at all, kept from the real environment.
const KEPT: &[&str] = &[
    "PATH",
    "TMPDIR",
    "TEMP",
    "TMP",
    "SYSTEMROOT",
    "SystemRoot",
    "WINDIR",
    "COMSPEC",
    "PATHEXT",
    "RUST_BACKTRACE",
    "LLVM_PROFILE_FILE",
];

/// The binary, with an environment of nothing but [`KEPT`] and a home in
/// `home`.
pub fn jired(home: &Path) -> Command {
    Command::from_std(jired_std(home))
}

/// [`jired`] as a plain `std` command, for what `assert_cmd` does not offer:
/// a stdout of the test's choosing.
pub fn jired_std(home: &Path) -> std::process::Command {
    program_std("jired", home)
}

/// Either binary of this package, by name, in the environment of [`jired`].
pub fn program(name: &str, home: &Path) -> Command {
    Command::from_std(program_std(name, home))
}

fn program_std(name: &str, home: &Path) -> std::process::Command {
    let mut cmd = std::process::Command::new(assert_cmd::cargo::cargo_bin(name));
    cmd.env_clear();
    for name in KEPT {
        if let Some(value) = std::env::var_os(name) {
            cmd.env(name, value);
        }
    }
    let config = home.join(".config");
    cmd.env("HOME", home)
        .env("USERPROFILE", home)
        .env("XDG_CONFIG_HOME", &config)
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .env("XDG_CACHE_HOME", home.join(".cache"))
        .env("XDG_STATE_HOME", home.join(".local/state"))
        .env("APPDATA", &config)
        .env("LOCALAPPDATA", home.join(".local"));
    cmd
}

/// A home for a command that has no test directory to put one in: one per
/// test process, empty when it starts.
pub fn process_home() -> PathBuf {
    static HOME: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
    HOME.get_or_init(|| tempfile::TempDir::new().expect("tempdir"))
        .path()
        .to_path_buf()
}
