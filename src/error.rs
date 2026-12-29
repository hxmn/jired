//! Error taxonomy and the stable exit-code table [M1.2].
//!
//! Every failure path in jired maps to exactly one [`ExitCode`]. The mapping is a
//! public contract documented in `docs/specs/SPEC-0001-commands.md` and consumed by agents,
//! so it must never drift silently: [`ExitCode::ALL`] is the one table, the
//! generated agent docs are rendered from it, and the tests below hold
//! the schema, the README and the specification to it.

use std::fmt;

/// Stable process exit codes (ADR-0015).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ExitCode {
    Success = 0,
    Generic = 1,
    Usage = 2,
    Auth = 3,
    Network = 4,
    Conflict = 5,
    LossyBlocked = 6,
    MissingValue = 7,
    Locked = 8,
    CorruptState = 9,
    UnsupportedServer = 10,
}

impl ExitCode {
    pub fn as_i32(self) -> i32 {
        self as i32
    }

    /// Every exit code, its error kind (none for success), and what it means
    /// to whoever reads it. Written once: it was copied by hand into five
    /// places, and nothing held them to each other.
    pub const ALL: &'static [(ExitCode, Option<&'static str>, &'static str)] = &[
        (ExitCode::Success, None, "success"),
        (ExitCode::Generic, Some("generic"), "generic error"),
        (ExitCode::Usage, Some("usage"), "usage error"),
        (ExitCode::Auth, Some("auth"), "authentication failure"),
        (ExitCode::Network, Some("network"), "network failure"),
        (
            ExitCode::Conflict,
            Some("conflict"),
            "conflict (`pull` wrote nothing, or `--strategy merge` wrote conflict markers; \
             `push` refused stale issues)",
        ),
        (
            ExitCode::LossyBlocked,
            Some("lossy"),
            "lossy conversion blocked",
        ),
        (
            ExitCode::MissingValue,
            Some("missing_value"),
            "required value missing in non-interactive mode",
        ),
        (
            ExitCode::Locked,
            Some("locked"),
            "workspace locked by another jired process",
        ),
        (
            ExitCode::CorruptState,
            Some("corrupt_state"),
            "local state database corrupt",
        ),
        (
            ExitCode::UnsupportedServer,
            Some("unsupported_server"),
            "unsupported Jira server, or a change it accepted and did not apply",
        ),
    ];
}

impl From<ExitCode> for std::process::ExitCode {
    fn from(code: ExitCode) -> Self {
        Self::from(code as u8)
    }
}

/// Machine-readable error category, emitted as `kind` in `jired/error/1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    Generic,
    Usage,
    Auth,
    Network,
    Conflict,
    Lossy,
    MissingValue,
    Locked,
    CorruptState,
    UnsupportedServer,
}

impl ErrorKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorKind::Generic => "generic",
            ErrorKind::Usage => "usage",
            ErrorKind::Auth => "auth",
            ErrorKind::Network => "network",
            ErrorKind::Conflict => "conflict",
            ErrorKind::Lossy => "lossy",
            ErrorKind::MissingValue => "missing_value",
            ErrorKind::Locked => "locked",
            ErrorKind::CorruptState => "corrupt_state",
            ErrorKind::UnsupportedServer => "unsupported_server",
        }
    }

    pub fn exit_code(self) -> ExitCode {
        match self {
            ErrorKind::Generic => ExitCode::Generic,
            ErrorKind::Usage => ExitCode::Usage,
            ErrorKind::Auth => ExitCode::Auth,
            ErrorKind::Network => ExitCode::Network,
            ErrorKind::Conflict => ExitCode::Conflict,
            ErrorKind::Lossy => ExitCode::LossyBlocked,
            ErrorKind::MissingValue => ExitCode::MissingValue,
            ErrorKind::Locked => ExitCode::Locked,
            ErrorKind::CorruptState => ExitCode::CorruptState,
            ErrorKind::UnsupportedServer => ExitCode::UnsupportedServer,
        }
    }
}

/// The single error type crossing command boundaries.
///
/// The payload is boxed so `Result<T>` stays pointer-sized: almost every
/// function in jired returns one, and the error path is the rare one.
/// Field access still reads naturally through [`Deref`](std::ops::Deref).
#[derive(Debug)]
pub struct JiredError(Box<ErrorRepr>);

/// Contents of a [`JiredError`].
///
/// `details` carries structured context that is serialized verbatim into the
/// `details` object of `jired/error/1`; it must never contain secrets.
#[derive(Debug)]
pub struct ErrorRepr {
    pub kind: ErrorKind,
    pub message: String,
    pub details: serde_json::Value,
    pub hint: Option<String>,
    source: Option<Box<dyn std::error::Error + Send + Sync + 'static>>,
}

impl std::ops::Deref for JiredError {
    type Target = ErrorRepr;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl JiredError {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self(Box::new(ErrorRepr {
            kind,
            message: message.into(),
            details: serde_json::Value::Object(serde_json::Map::new()),
            hint: None,
            source: None,
        }))
    }

    pub fn generic(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Generic, message)
    }
    pub fn usage(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Usage, message)
    }
    pub fn auth(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Auth, message)
    }
    pub fn network(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Network, message)
    }
    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Conflict, message)
    }
    pub fn lossy(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Lossy, message)
    }
    pub fn missing_value(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::MissingValue, message)
    }
    pub fn locked(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Locked, message)
    }
    pub fn corrupt(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::CorruptState, message)
    }
    pub fn unsupported_server(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::UnsupportedServer, message)
    }

    pub fn with_details(mut self, details: serde_json::Value) -> Self {
        self.0.details = details;
        self
    }

    pub fn with_detail(mut self, key: &str, value: impl Into<serde_json::Value>) -> Self {
        if let serde_json::Value::Object(map) = &mut self.0.details {
            map.insert(key.to_string(), value.into());
        }
        self
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.0.hint = Some(hint.into());
        self
    }

    pub fn with_source(
        mut self,
        source: impl Into<Box<dyn std::error::Error + Send + Sync + 'static>>,
    ) -> Self {
        self.0.source = Some(source.into());
        self
    }

    pub fn exit_code(&self) -> ExitCode {
        self.0.kind.exit_code()
    }

    /// The message with every cause behind it: what a person or an agent is shown.
    pub fn chain(&self) -> String {
        format!("{self:#}")
    }

    /// The `jired/error/1` payload written to stderr in `--json` mode.
    pub fn to_json(&self) -> serde_json::Value {
        let mut obj = serde_json::Map::new();
        obj.insert("schema".into(), "jired/error/1".into());
        obj.insert(
            "code".into(),
            serde_json::Value::from(self.exit_code().as_i32()),
        );
        obj.insert("kind".into(), self.0.kind.as_str().into());
        // Includes the cause: `i/o error` alone tells an agent nothing (ADR-0063).
        obj.insert("message".into(), self.chain().into());
        let mut details = self.0.details.clone();
        if let (Some(source), serde_json::Value::Object(map)) = (&self.0.source, &mut details) {
            map.entry("cause")
                .or_insert_with(|| cause_chain(source.as_ref()).into());
        }
        obj.insert("details".into(), details);
        if let Some(hint) = &self.0.hint {
            obj.insert("hint".into(), hint.clone().into());
        }
        serde_json::Value::Object(obj)
    }
}

/// An error and every error behind it, outermost first.
fn cause_chain(e: &(dyn std::error::Error + 'static)) -> String {
    let mut parts = vec![e.to_string()];
    let mut next = e.source();
    while let Some(inner) = next {
        let text = inner.to_string();
        if !parts.last().is_some_and(|p| p.contains(&text)) {
            parts.push(text);
        }
        next = inner.source();
    }
    parts.join(": ")
}

/// The message alone; `{:#}` adds the causes, as `anyhow` does.
impl fmt::Display for JiredError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.message)?;
        match &self.0.source {
            Some(source) if f.alternate() => write!(f, ": {}", cause_chain(source.as_ref())),
            _ => Ok(()),
        }
    }
}

impl std::error::Error for JiredError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.0
            .source
            .as_ref()
            .map(|b| b.as_ref() as &(dyn std::error::Error + 'static))
    }
}

pub type Result<T> = std::result::Result<T, JiredError>;

/// Wrap an i/o failure with the path it happened to.
///
/// The blanket `From<io::Error>` cannot know the path, and "No such file or
/// directory" without a filename is close to useless. Every `fs::` call site
/// that knows its path should route through this instead of a bare `?`.
pub fn io_error(what: &str, path: impl AsRef<std::path::Path>, e: std::io::Error) -> JiredError {
    let is_denied = e.kind() == std::io::ErrorKind::PermissionDenied;
    let kind = if is_denied || e.kind() == std::io::ErrorKind::NotFound {
        ErrorKind::Usage
    } else {
        ErrorKind::Generic
    };
    let path = path.as_ref().display();
    let err = JiredError::new(kind, format!("cannot {what} {path}"))
        .with_detail("path", path.to_string())
        .with_source(e);
    if is_denied {
        err.with_hint("check the file's owner and permissions")
    } else {
        err
    }
}

/// Convenience for `map_err` at an `fs::` call site.
pub fn io_ctx(
    what: &'static str,
    path: impl AsRef<std::path::Path>,
) -> impl FnOnce(std::io::Error) -> JiredError {
    let path = path.as_ref().to_path_buf();
    move |e| io_error(what, path, e)
}

impl From<std::io::Error> for JiredError {
    fn from(e: std::io::Error) -> Self {
        JiredError::generic("i/o error").with_source(e)
    }
}

impl From<rusqlite::Error> for JiredError {
    fn from(e: rusqlite::Error) -> Self {
        // People delete a database called corrupt, so only real damage says so (ADR-0063).
        use rusqlite::ffi::ErrorCode;
        let (kind, hint) = match &e {
            rusqlite::Error::SqliteFailure(f, _) => match f.code {
                ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked => (
                    ErrorKind::Locked,
                    Some("another jired process is using this workspace; wait for it to finish"),
                ),
                ErrorCode::ReadOnly | ErrorCode::CannotOpen | ErrorCode::PermissionDenied => (
                    ErrorKind::Generic,
                    Some("check that .jired/ is writable by you"),
                ),
                ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase => (
                    ErrorKind::CorruptState,
                    Some("run `jired doctor`; if it is state.db, deleting it and running `jired fetch` rebuilds it"),
                ),
                _ => (ErrorKind::Generic, None),
            },
            _ => (ErrorKind::Generic, None),
        };
        let err = JiredError::new(kind, "database error").with_source(e);
        match hint {
            Some(h) => err.with_hint(h),
            None => err,
        }
    }
}

impl From<serde_json::Error> for JiredError {
    fn from(e: serde_json::Error) -> Self {
        JiredError::generic("json error").with_source(e)
    }
}

impl From<serde_yaml_ng::Error> for JiredError {
    fn from(e: serde_yaml_ng::Error) -> Self {
        JiredError::generic("yaml error").with_source(e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A machine reading the error learns what a person does: the cause is in
    /// the message and, on its own, under `details.cause`.
    #[test]
    fn the_cause_reaches_the_json() {
        let io = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied");
        let json = JiredError::from(io).to_json();
        assert_eq!(json["message"], "i/o error: denied");
        assert_eq!(json["details"]["cause"], "denied");
    }

    /// The exit-code table is a public contract; this test is its lock.
    #[test]
    fn kind_to_exit_code_mapping_is_stable() {
        let cases = [
            (ErrorKind::Generic, 1, "generic"),
            (ErrorKind::Usage, 2, "usage"),
            (ErrorKind::Auth, 3, "auth"),
            (ErrorKind::Network, 4, "network"),
            (ErrorKind::Conflict, 5, "conflict"),
            (ErrorKind::Lossy, 6, "lossy"),
            (ErrorKind::MissingValue, 7, "missing_value"),
            (ErrorKind::Locked, 8, "locked"),
            (ErrorKind::CorruptState, 9, "corrupt_state"),
            (ErrorKind::UnsupportedServer, 10, "unsupported_server"),
        ];
        for (kind, code, name) in cases {
            assert_eq!(kind.exit_code().as_i32(), code, "{name}");
            assert_eq!(kind.as_str(), name);
        }
    }

    /// `Result<T>` is on every hot path; the error must not bloat it.
    #[test]
    fn result_stays_small() {
        assert_eq!(
            std::mem::size_of::<JiredError>(),
            std::mem::size_of::<usize>()
        );
    }

    /// The message says what failed; the cause is behind it, and in the chain once.
    #[test]
    fn a_converted_error_states_its_cause_once() {
        let io = std::io::Error::new(std::io::ErrorKind::NotFound, "no such file");
        let err: JiredError = io.into();
        assert_eq!(err.to_string(), "i/o error");
        assert_eq!(err.chain(), "i/o error: no such file");
    }

    /// Every link of the chain is printed, not the first alone.
    #[test]
    fn the_chain_reaches_the_innermost_cause() {
        let io = std::io::Error::new(std::io::ErrorKind::NotFound, "no such file");
        let inner = JiredError::usage("cannot read a.toml").with_source(io);
        let outer = JiredError::usage("no template").with_source(inner);
        assert_eq!(
            outer.chain(),
            "no template: cannot read a.toml: no such file"
        );
    }

    /// Not every SQLite failure is corruption; saying so sends people to delete
    /// a database that is fine.
    #[test]
    fn sqlite_failures_keep_their_own_kinds() {
        let busy = rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(5),
            Some("database is locked".into()),
        );
        assert_eq!(JiredError::from(busy).exit_code(), ExitCode::Locked);

        let corrupt =
            rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(11), Some("malformed".into()));
        let err = JiredError::from(corrupt);
        assert_eq!(err.exit_code(), ExitCode::CorruptState);
        assert!(err.hint.is_some(), "corruption must say how to recover");
    }

    /// A pathless "No such file or directory" is close to useless.
    #[test]
    fn io_errors_name_the_path_they_happened_to() {
        let err = io_error(
            "read",
            "/tmp/PROJ-1.md",
            std::io::Error::new(std::io::ErrorKind::NotFound, "nope"),
        );
        assert!(err.message.contains("/tmp/PROJ-1.md"), "{}", err.message);
        assert_eq!(err.details["path"], "/tmp/PROJ-1.md");
    }

    #[test]
    fn error_json_shape() {
        let err = JiredError::conflict("stale")
            .with_detail("issue", "PROJ-1")
            .with_hint("run jired pull");
        let json = err.to_json();
        assert_eq!(json["schema"], "jired/error/1");
        assert_eq!(json["code"], 5);
        assert_eq!(json["kind"], "conflict");
        assert_eq!(json["details"]["issue"], "PROJ-1");
        assert_eq!(json["hint"], "run jired pull");
    }

    fn read(name: &str) -> String {
        std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(name))
            .unwrap()
            .replace("\r\n", "\n")
    }

    #[test]
    fn the_error_schema_lists_exactly_the_codes_and_kinds() {
        let schema: serde_json::Value = serde_json::from_str(&read("schemas/error.json")).unwrap();
        let codes: Vec<i64> = schema["properties"]["code"]["enum"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_i64().unwrap())
            .collect();
        let kinds: Vec<&str> = schema["properties"]["kind"]["enum"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        let failures: Vec<_> = ExitCode::ALL
            .iter()
            .filter(|(_, kind, _)| kind.is_some())
            .collect();
        assert_eq!(
            codes,
            failures
                .iter()
                .map(|(c, _, _)| i64::from(c.as_i32()))
                .collect::<Vec<_>>()
        );
        assert_eq!(
            kinds,
            failures
                .iter()
                .map(|(_, k, _)| k.unwrap())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn the_readme_table_is_the_table() {
        let readme = read("README.md");
        for (code, _, meaning) in ExitCode::ALL {
            let row = format!("| {} | {meaning} |", code.as_i32());
            assert!(readme.contains(&row), "README.md has no row `{row}`");
        }
    }

    #[test]
    fn the_specification_names_every_code() {
        let spec = read("docs/specs/SPEC-0001-commands.md");
        let line = spec
            .lines()
            .skip_while(|l| !l.starts_with("**Exit codes:**"))
            .take(3)
            .collect::<Vec<_>>()
            .join(" ");
        for (code, kind, _) in ExitCode::ALL {
            let name = kind.unwrap_or("ok").replace('_', " ");
            let short = name.split(' ').next().unwrap();
            assert!(
                line.contains(&format!("`{}`", code.as_i32())) && line.contains(short),
                "commands.md's exit-code line lacks {} ({name}): {line}",
                code.as_i32()
            );
        }
    }
}
