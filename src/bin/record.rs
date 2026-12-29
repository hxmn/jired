//! The `jired-record` command, which records fixtures from a live Jira.

fn main() -> std::process::ExitCode {
    jired::record()
}
