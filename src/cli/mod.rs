//! Command-line surface and dispatch.
//!
//! Every value a command needs is resolvable through the chain in
//! [`crate::config`]; the flags here are only its highest-priority rung.

pub mod about;
pub mod cmd;
pub mod context;
pub mod render;

use crate::error::{ExitCode, JiredError};
use crate::json::Out;
use clap::{Args, CommandFactory, Parser, Subcommand};
use std::ffi::OsString;
use std::path::PathBuf;

/// What `-V` prints: the release, the commit it was built from, and when.
pub const VERSION: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    " (",
    env!("JIRED_COMMIT"),
    " ",
    env!("JIRED_BUILD_TIME"),
    ")"
);

/// What `--version` prints: the same, plus the compiler.
pub const LONG_VERSION: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    "\ncommit:  ",
    env!("JIRED_COMMIT"),
    "\nbuilt:   ",
    env!("JIRED_BUILD_TIME"),
    "\nrustc:   ",
    env!("JIRED_RUSTC")
);

const EXAMPLES: &str = "\
Examples:
  jired init                      set up this directory against a Jira project
  jired pull                      write issue files and say what changed
  jired diff                      review local edits before sending them
  jired push --dry-run            show the exact API calls, send nothing
  jired push                      apply

Run `jired help <command>` for a command's own options.";

#[derive(Parser, Debug)]
#[command(
    name = "jired",
    version = VERSION,
    long_version = LONG_VERSION,
    about = "Work with Jira issues as Markdown files, offline-first",
    long_about = "Work with Jira issues as Markdown files, offline-first.\n\n\
                  Issues are fetched into the current directory as `.md` files and \
                  synced back with a git-like cycle: fetch, pull, diff, push. All \
                  reads and edits work without a network.",
    after_help = EXAMPLES,
    arg_required_else_help = true,
)]
pub struct Cli {
    #[command(flatten)]
    pub about: about::AboutArgs,

    #[command(flatten)]
    pub global: GlobalArgs,

    /// Left out only beside a flag of [`about::AboutArgs`]: [`parse`] sees to it.
    #[command(subcommand)]
    pub command: Option<Command>,
}

/// Parses a command line, program name first.
fn parse(argv: &[OsString]) -> Result<Cli, clap::Error> {
    let cli = Cli::try_parse_from(argv)?;
    if cli.command.is_none() && !cli.about.is_asked() {
        Cli::command()
            .subcommand_required(true)
            .try_get_matches_from(argv)?;
    }
    Ok(cli)
}

/// Flags every command understands.
///
/// Grouped under their own help heading and displayed last, so a command's own
/// options are what the reader sees first.
#[derive(Args, Debug, Clone, Default)]
#[command(next_help_heading = "Global options", next_display_order = 900)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a flag of the command"
)]
pub struct GlobalArgs {
    /// Emit machine-readable JSON on stdout; human text goes to stderr
    #[arg(long, global = true)]
    pub json: bool,

    /// Never prompt; fail with exit code 7 if a required value is missing
    /// [env: `JIRED_NO_INPUT`] [config: `ui.no_input`]
    #[arg(long, global = true)]
    pub no_input: bool,

    /// Assume yes for confirmations
    #[arg(long, short = 'y', global = true)]
    pub yes: bool,

    /// Suppress informational output
    #[arg(long, short = 'q', global = true)]
    pub quiet: bool,

    /// Say nothing at all unless the command fails
    ///
    /// Everything `--quiet` silences, plus the warnings and the retry log that
    /// still reach stderr without it — for a cron job or a CI step that should
    /// speak only when something went wrong. The error and the exit code
    /// survive: an exit code with no reason is not something anyone can act on.
    /// `--json` keeps its result document, warnings and all.
    #[arg(long, global = true, conflicts_with = "verbose")]
    pub silent: bool,

    /// Keep only these paths of the --json document: `dirty,results.ok`
    ///
    /// Dotted names walk objects and map over arrays, so `results.ok` keeps the
    /// `ok` of every result. `schema` is always kept. A projected document no
    /// longer matches its published schema — that is what was asked for.
    #[arg(long, global = true, value_name = "PATHS", value_delimiter = ',')]
    pub fields: Vec<String>,

    /// Drop null and empty values from the --json document
    #[arg(long, global = true)]
    pub json_compact: bool,

    /// Increase log verbosity (-v debug, -vv trace)
    #[arg(long, short = 'v', global = true, action = clap::ArgAction::Count)]
    pub verbose: u8,

    /// When to colour output
    #[arg(long, global = true, value_name = "WHEN", default_value = "auto")]
    pub color: crate::style::ColorChoice,

    /// Plain output, no colour — the same as `--color never`
    ///
    /// The spelling everything else uses, so nobody has to discover that this
    /// tool calls it `--color never`.
    #[arg(long, global = true, conflicts_with = "color")]
    pub no_color: bool,

    /// Workspace directory (defaults to the current directory)
    #[arg(long, global = true, value_name = "PATH", value_hint = clap::ValueHint::DirPath)]
    pub dir: Option<PathBuf>,

    /// Another config file, read before the workspace's and the user's
    #[arg(long, global = true, value_name = "PATH", value_hint = clap::ValueHint::FilePath)]
    pub config: Option<PathBuf>,

    /// Project key [env: `JIRED_PROJECT`] [config: workspace.project]
    #[arg(long, global = true, value_name = "KEY")]
    pub project: Option<String>,

    /// Extra CA bundle (PEM) for self-signed instances
    /// [env: `JIRED_CA_CERT`] [config: `tls.ca_cert`]
    #[arg(long, global = true, value_name = "PATH", value_hint = clap::ValueHint::FilePath)]
    pub ca_cert: Option<PathBuf>,

    /// Skip TLS certificate verification (dangerous)
    /// [env: `JIRED_INSECURE`] [config: tls.insecure]
    #[arg(long, global = true)]
    pub insecure: bool,
}

impl GlobalArgs {
    /// What the two colour flags add up to.
    ///
    /// `--no-color` is the shorthand; `--color` is the one that can also say
    /// `always`. They conflict at the parser, so only one is ever set.
    pub fn color_choice(&self) -> crate::style::ColorChoice {
        if self.no_color {
            crate::style::ColorChoice::Never
        } else {
            self.color
        }
    }
}

/// How to reach and authenticate against Jira.
///
/// Only `init` and `doctor` act on these: every other command uses the account
/// `init` stored. Keeping them off the global list is what stops
/// `jired pull --url other` from looking like it switches servers when it does
/// not.
#[derive(Args, Clone, Default)]
#[command(next_help_heading = "Connection")]
pub struct ConnectionArgs {
    /// Jira base URL [env: `JIRED_URL`] [config: server.url]
    #[arg(long, value_name = "URL")]
    pub url: Option<String>,

    /// API token or personal access token [env: `JIRED_TOKEN`]
    #[arg(long, value_name = "TOKEN", hide_env_values = true)]
    pub token: Option<String>,

    /// Account email for Jira Cloud [env: `JIRED_EMAIL`] [config: auth.email]
    #[arg(long, value_name = "EMAIL")]
    pub email: Option<String>,

    /// Authentication method [env: `JIRED_AUTH`] [config: auth.kind]
    #[arg(long, value_name = "KIND")]
    pub auth: Option<crate::api::AuthKind>,

    /// Deployment kind [env: `JIRED_DEPLOYMENT`] [config: server.deployment]
    #[arg(long, value_name = "KIND")]
    pub deployment: Option<crate::api::Deployment>,

    /// Store credentials unencrypted when no keychain is available
    #[arg(long)]
    pub insecure_store: bool,
}

/// By hand, so `--token` never prints.
impl std::fmt::Debug for ConnectionArgs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnectionArgs")
            .field("url", &self.url)
            .field("token", &self.token.as_ref().map(|_| "<redacted>"))
            .field("email", &self.email)
            .field("auth", &self.auth)
            .field("deployment", &self.deployment)
            .finish_non_exhaustive()
    }
}

/// Every command, in the order `--help` lists them: alphabetical.
///
/// Not the order somebody works in — fetch, pull, edit, push — because a help
/// listing is not a tutorial: it is where you go having half-remembered a name,
/// and the only order that answers "is there one called `watch`" is the one a
/// dictionary uses. The `run` match below follows the same order so the two
/// cannot drift.
#[derive(Subcommand, Debug)]
pub enum Command {
    /// Assign an issue
    Assign(cmd::assign::AssignArgs),
    /// Stage a file for upload to an issue
    Attach(cmd::attach::AttachArgs),
    /// Work with attachments
    #[command(subcommand)]
    Attachments(cmd::attach::AttachmentsCmd),
    /// List boards
    Boards(cmd::list::BoardsArgs),
    /// Remove files whose issues left the workspace scope
    Clean(cmd::clean::CleanArgs),
    /// Add a comment to an issue
    Comment(cmd::comment::CommentArgs),
    /// Generate a shell completion script
    Completion(cmd::completion::CompletionArgs),
    /// Read and write configuration
    #[command(subcommand)]
    Config(cmd::config::ConfigCmd),
    /// Create a new issue locally
    Create(cmd::create::CreateArgs),
    /// Show differences between working copy, base, and remote
    Diff(cmd::diff::DiffArgs),
    /// Check the workspace over and repair what can be repaired
    Doctor(cmd::doctor::DoctorArgs),
    /// Edit an issue in a form
    Edit(cmd::edit::EditArgs),
    /// Download remote state into the local snapshot without touching files
    Fetch(cmd::fetch::FetchArgs),
    /// Write the server's own description of its REST API to a directory
    FetchSpec(cmd::fetch_spec::FetchSpecArgs),
    /// What this instance's fields are called
    Fields(cmd::fields::FieldsArgs),
    /// Work with saved filters: show, create, edit, share, delete, run
    #[command(subcommand)]
    Filter(cmd::filter::FilterCmd),
    /// List saved filters you own or have starred
    Filters(cmd::filter::FiltersArgs),
    /// Work with groups on the server: show, create, delete, add and remove members
    #[command(subcommand)]
    Group(cmd::group::GroupCmd),
    /// List the server's groups
    Groups(cmd::group::GroupsArgs),
    /// Authenticate, pick a project, and set up the workspace
    #[command(after_help = cmd::init::AFTER_HELP)]
    Init(cmd::init::InitArgs),
    /// Write the agent instructions and the read-only command permissions
    InitAgents(cmd::init_agents::InitAgentsArgs),
    /// List the instance's issue types
    IssueTypes(cmd::catalog::IssueTypesArgs),
    /// Put a label on issues, or take one off
    #[command(subcommand)]
    Label(cmd::label::LabelCmd),
    /// Link an issue to another, or to a web page
    Link(cmd::link::LinkArgs),
    /// List the instance's issue link types and their directions
    LinkTypes(cmd::catalog::LinkTypesArgs),
    /// Which issues in this workspace match, without asking the server
    List(cmd::list_issues::ListArgs),
    /// Show what changed, newest first — the whole workspace, or one issue
    Log(cmd::log::LogArgs),
    /// Book time against an issue
    Logwork(cmd::logwork::LogworkArgs),
    /// Open an issue in the browser
    Open(cmd::open::OpenArgs),
    /// Move sub-tasks under a different parent
    Parent(cmd::parent::ParentArgs),
    /// Work with permission schemes: show, create, edit, assign, delete
    #[command(subcommand)]
    PermissionScheme(cmd::permission_scheme::PermissionSchemeCmd),
    /// List the instance's permission schemes
    PermissionSchemes(cmd::permission_scheme::PermissionSchemesArgs),
    /// List the instance's priorities, highest first
    Priorities(cmd::catalog::PrioritiesArgs),
    /// List projects
    Projects(cmd::list::ProjectsArgs),
    /// Fetch and merge remote changes into the working copy
    Pull(cmd::pull::PullArgs),
    /// Send local changes to Jira
    Push(cmd::push::PushArgs),
    /// Work with project versions: create, edit, ship, archive
    #[command(subcommand)]
    Release(cmd::release::ReleaseCmd),
    /// List the project's versions
    Releases(cmd::release::ReleasesArgs),
    /// Read the working copy back as figures
    #[command(subcommand)]
    Report(cmd::report::ReportCmd),
    /// Drop local changes and go back to the last sync
    Reset(cmd::reset::ResetArgs),
    /// List the instance's resolutions
    Resolutions(cmd::catalog::ResolutionsArgs),
    /// Resolve recorded conflicts
    Resolve(cmd::resolve::ResolveArgs),
    /// Work with the instance's project roles: create, edit, delete
    #[command(subcommand)]
    Role(cmd::role::RoleCmd),
    /// List the instance's project roles
    Roles(cmd::role::RolesArgs),
    /// Print JSON Schemas for outputs and the frontmatter format
    Schema(cmd::schema::SchemaArgs),
    /// Run a JQL search
    Search(cmd::search::SearchArgs),
    /// Write any editable field on any number of issues
    Set(cmd::set::SetArgs),
    /// Everything the workspace knows about issues, or the parts of them asked for
    Show(cmd::show::ShowArgs),
    /// Work with sprints
    #[command(subcommand)]
    Sprint(cmd::sprint::SprintCmd),
    /// List sprints
    Sprints(cmd::list::SprintsArgs),
    /// List the instance's workflow statuses
    Statuses(cmd::catalog::StatusesArgs),
    /// One-screen overview of the workspace
    #[command(visible_alias = "st")]
    Status(cmd::status::StatusArgs),
    /// Change an issue's workflow status
    Transition(cmd::transition::TransitionArgs),
    /// Take a link off an issue
    Unlink(cmd::link::UnlinkArgs),
    /// Look up and administer users on the server
    #[command(subcommand)]
    User(cmd::user::UserCmd),
    /// The people this workspace knows, and the mention that names each
    Users(cmd::users::UsersArgs),
    /// Which binary this is, and what changed in it
    Version(cmd::version::VersionArgs),
    /// Watch issues, or stop watching them, on a screen of tick boxes
    Watch(cmd::watch::WatchArgs),
    /// Show the authenticated account
    Whoami(cmd::whoami::WhoamiArgs),
}

/// Shown on every run whose traffic is unverified, whether the setting came
/// from `--insecure`, `JIRED_INSECURE` or `tls.insecure` in a config file.
pub const INSECURE_TLS_WARNING: &str =
    "TLS certificate verification is disabled (--insecure / tls.insecure); \
     traffic can be intercepted";

/// Runs `jired` with the arguments of this process.
pub fn main() -> std::process::ExitCode {
    let argv: Vec<OsString> = std::env::args_os().collect();
    match parse(&argv) {
        Ok(cli) => run(&cli).into(),
        Err(e) => refuse(
            &e,
            "`jired help` lists the commands, `jired <command> --help` their flags",
        ),
    }
}

/// Reports what clap did not run: a usage error, the help or the version.
pub(crate) fn refuse(err: &clap::Error, hint: &str) -> std::process::ExitCode {
    // With `--json` a bad flag is a `jired/error/1`, not clap's prose (ADR-0062).
    if !wants_json() || !err.use_stderr() {
        err.exit();
    }
    let text = err.render().to_string();
    let message = text
        .lines()
        .next()
        .unwrap_or_default()
        .trim_start_matches("error: ")
        .to_string();
    let usage = JiredError::usage(message)
        .with_detail("clap", format!("{:?}", err.kind()))
        .with_hint(hint);
    eprintln!("{}", usage.to_json());
    usage.exit_code().into()
}

/// `--json` among the arguments, for an error clap raises before there is a
/// parsed flag to ask.
fn wants_json() -> bool {
    std::env::args_os().skip(1).any(|a| a == "--json")
}

pub fn run(cli: &Cli) -> ExitCode {
    // A reading command's output is its answer, not narration (ADR-0062).
    let answers = cli.about.is_asked() || cli.command.as_ref().is_some_and(prints_its_answer);
    let quiet = cli.global.quiet && !answers;
    let out = if cli.global.silent {
        Out::silent(cli.global.json)
    } else {
        Out::new(cli.global.json, quiet)
    };
    crate::style::init(cli.global.color_choice());
    crate::json::set_shape(crate::json::Shape {
        fields: cli.global.fields.clone(),
        compact: cli.global.json_compact,
    });
    crate::json::set_verbose(cli.global.verbose > 0);
    crate::json::set_json_mode(cli.global.json);
    init_tracing(cli.global.verbose, cli.global.silent, cli.global.json);
    if cli.global.json {
        json_panic_hook();
    }

    // Warned here too: a command may fail before a `Context` exists (ADR-0062).
    if cli.global.insecure {
        out.warn(INSECURE_TLS_WARNING);
    }

    // A closed pipe must not turn a later failure into success (ADR-0062).
    let result = dispatch(cli, out);

    match result {
        Ok(code) => code,
        Err(err) => {
            let err =
                cmd::holding::not_one_itself(&cli.global, || invoked(std::env::args_os()), err);
            out.report_error(&err);
            err.exit_code()
        }
    }
}

/// The subcommand path in `args`, `["sprint", "add"]`, for an error that
/// repeats it. Parsed again, because the derived [`Command`] cannot name
/// itself; empty when `args` do not parse.
fn invoked(args: impl IntoIterator<Item = OsString>) -> Vec<String> {
    let Ok(matches) = Cli::command().try_get_matches_from(args) else {
        return Vec::new();
    };
    let mut path = Vec::new();
    let mut at = &matches;
    while let Some((name, sub)) = at.subcommand() {
        path.push(name.to_string());
        at = sub;
    }
    path
}

/// A command whose stdout is what it was run for, rather than an account of
/// what it did.
fn prints_its_answer(command: &Command) -> bool {
    match command {
        Command::Boards(_)
        | Command::Completion(_)
        | Command::Config(_)
        | Command::Diff(_)
        | Command::Fields(_)
        | Command::Filters(_)
        | Command::Groups(_)
        | Command::IssueTypes(_)
        | Command::LinkTypes(_)
        | Command::List(_)
        | Command::Log(_)
        | Command::PermissionSchemes(_)
        | Command::Priorities(_)
        | Command::Projects(_)
        | Command::Releases(_)
        | Command::Report(_)
        | Command::Resolutions(_)
        | Command::Roles(_)
        | Command::Schema(_)
        | Command::Search(_)
        | Command::Show(_)
        | Command::Sprints(_)
        | Command::Status(_)
        | Command::Statuses(_)
        | Command::Users(_)
        | Command::Version(_)
        | Command::Whoami(_) => true,
        Command::InitAgents(a) => a.print,
        Command::Group(a) => a.prints_its_answer(),
        Command::PermissionScheme(a) => a.prints_its_answer(),
        Command::User(a) => a.prints_its_answer(),
        _ => false,
    }
}

fn dispatch(cli: &Cli, out: Out) -> crate::error::Result<ExitCode> {
    let g = &cli.global;
    if cli.about.is_asked() {
        return cli.about.print(cmd::init_agents::render_spec, out);
    }
    let Some(command) = &cli.command else {
        return Err(JiredError::usage("no command given"));
    };
    match command {
        Command::Assign(a) => cmd::assign::run(g, a, out),
        Command::Attach(a) => cmd::attach::run(g, a, out),
        Command::Attachments(a) => cmd::attach::run_attachments(g, a, out),
        Command::Boards(a) => cmd::list::run_boards(g, a, out),
        Command::Clean(a) => cmd::clean::run(g, a, out),
        Command::Comment(a) => cmd::comment::run(g, a, out),
        Command::Completion(a) => Ok(cmd::completion::run(a)),
        Command::Config(a) => cmd::config::run(g, a, out),
        Command::Create(a) => cmd::create::run(g, a, out),
        Command::Diff(a) => cmd::diff::run(g, a, out),
        Command::Doctor(a) => cmd::doctor::run(g, a, out),
        Command::Edit(a) => cmd::edit::run(g, a, out),
        Command::Fetch(a) => cmd::fetch::run(g, a, out),
        Command::FetchSpec(a) => cmd::fetch_spec::run(g, a, out),
        Command::Fields(a) => cmd::fields::run(g, a, out),
        Command::Filter(a) => cmd::filter::run(g, a, out),
        Command::Filters(a) => cmd::filter::run_list(g, a, out),
        Command::Group(a) => cmd::group::run(g, a, out),
        Command::Groups(a) => cmd::group::run_list(g, a, out),
        Command::Init(a) => cmd::init::run(g, a, out),
        Command::InitAgents(a) => cmd::init_agents::run(g, a, out),
        Command::IssueTypes(a) => cmd::catalog::run_issue_types(g, a, out),
        Command::Label(a) => cmd::label::run(g, a, out),
        Command::Link(a) => cmd::link::run_link(g, a, out),
        Command::LinkTypes(a) => cmd::catalog::run_link_types(g, a, out),
        Command::List(a) => cmd::list_issues::run(g, a, out),
        Command::Log(a) => cmd::log::run(g, a, out),
        Command::Logwork(a) => cmd::logwork::run(g, a, out),
        Command::Open(a) => cmd::open::run(g, a, out),
        Command::Parent(a) => cmd::parent::run(g, a, out),
        Command::PermissionScheme(a) => cmd::permission_scheme::run(g, a, out),
        Command::PermissionSchemes(a) => cmd::permission_scheme::run_list(g, a, out),
        Command::Priorities(a) => cmd::catalog::run_priorities(g, a, out),
        Command::Projects(a) => cmd::list::run_projects(g, a, out),
        Command::Pull(a) => cmd::pull::run(g, a, out),
        Command::Push(a) => cmd::push::run(g, a, out),
        Command::Release(a) => cmd::release::run(g, a, out),
        Command::Releases(a) => cmd::release::run_list(g, a, out),
        Command::Report(a) => cmd::report::run(g, a, out),
        Command::Reset(a) => cmd::reset::run(g, a, out),
        Command::Resolutions(a) => cmd::catalog::run_resolutions(g, a, out),
        Command::Resolve(a) => cmd::resolve::run(g, a, out),
        Command::Role(a) => cmd::role::run(g, a, out),
        Command::Roles(a) => cmd::role::run_list(g, a, out),
        Command::Schema(a) => cmd::schema::run(a, out),
        Command::Search(a) => cmd::search::run(g, a, out),
        Command::Set(a) => cmd::set::run(g, a, out),
        Command::Show(a) => cmd::show::run(g, a, out),
        Command::Sprint(a) => cmd::sprint::run(g, a, out),
        Command::Sprints(a) => cmd::list::run_sprints(g, a, out),
        Command::Status(a) => cmd::status::run(g, a, out),
        Command::Statuses(a) => cmd::catalog::run_statuses(g, a, out),
        Command::Transition(a) => cmd::transition::run(g, a, out),
        Command::Unlink(a) => cmd::link::run_unlink(g, a, out),
        Command::User(a) => cmd::user::run(g, a, out),
        Command::Users(a) => cmd::users::run(g, a, out),
        Command::Version(a) => cmd::version::run(a, out),
        Command::Watch(a) => cmd::watch::run(g, a, out),
        Command::Whoami(a) => cmd::whoami::run(g, a, out),
    }
}

pub(crate) fn init_tracing(verbose: u8, silent: bool, json: bool) {
    use tracing_subscriber::layer::SubscriberExt;
    use tracing_subscriber::util::SubscriberInitExt;
    use tracing_subscriber::EnvFilter;
    // With `--json`, stderr holds only the error, so warnings are parked (ADR-0062).
    let asked = verbose > 0 || std::env::var_os("JIRED_LOG").is_some();
    if json && !asked {
        let _ = tracing_subscriber::registry()
            .with(Parked)
            .with(EnvFilter::new(if silent { "error" } else { "warn" }))
            .try_init();
        return;
    }
    let default = log_filter(verbose, silent);
    let filter = EnvFilter::try_from_env("JIRED_LOG").unwrap_or_else(|_| EnvFilter::new(default));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_target(false)
        .try_init();
}

/// A tracing layer that keeps each event's message as a parked warning.
struct Parked;

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for Parked {
    fn on_event(&self, event: &tracing::Event<'_>, _: tracing_subscriber::layer::Context<'_, S>) {
        struct Message(String);
        impl tracing::field::Visit for Message {
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                if field.name() == "message" {
                    self.0 = format!("{value:?}");
                }
            }
            fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
                if field.name() == "message" {
                    self.0 = value.to_string();
                }
            }
        }
        let mut message = Message(String::new());
        event.record(&mut message);
        if !message.0.is_empty() {
            crate::json::park(message.0);
        }
    }
}

/// In `--json` mode a panic is a `jired/error/1` on stderr and exit 1, as
/// any other failure is: the default hook printed prose and exited 101, a
/// code outside the documented table. The hook installed before it (the
/// terminal restore a screen sets) runs first.
fn json_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        previous(info);
        let place = info
            .location()
            .map_or_default(|l| format!(" at {}:{}", l.file(), l.line()));
        let what = info
            .payload()
            .downcast_ref::<&str>()
            .map(std::string::ToString::to_string)
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "a panic with no message".into());
        let err = JiredError::generic(format!("jired crashed: {what}{place}"))
            .with_hint("this is a bug in jired; please report it with the command that caused it");
        eprintln!("{}", err.to_json());
        std::process::exit(err.exit_code().as_i32());
    }));
}

/// The log level each verbosity means.
///
/// `--silent` lowers the floor below `warn`, which is where the retries live: a
/// pull that reaches a slow server writes a line per attempt, and those are the
/// loudest thing left once `--quiet` has taken the narration. `error` rather
/// than `off`, because a log line at that level is about the failure the exit
/// code is already reporting.
fn log_filter(verbose: u8, silent: bool) -> &'static str {
    match (silent, verbose) {
        (true, _) => "error",
        (false, 0) => "warn",
        (false, 1) => "info,jired=debug",
        (false, _) => "debug,jired=trace",
    }
}

/// Marker for command paths that a later milestone delivers.
///
/// A usage error, not a generic one: the user asked for something jired does not
/// do, which is the same class of mistake as a bad flag, and an agent has to be
/// able to tell "unimplemented" from "crashed". `instead` is what to do today;
/// the milestone id is internal roadmap vocabulary and stays out of the message.
pub(crate) fn not_yet(what: &str, milestone: &str, instead: &str) -> JiredError {
    JiredError::usage(format!("`{what}` is not implemented yet"))
        .with_detail("milestone", milestone)
        .with_hint(instead)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The token never prints, whatever formats the arguments.
    #[test]
    fn a_token_on_the_command_line_does_not_print() {
        let args = ConnectionArgs {
            token: Some("s3cret-token".into()),
            ..Default::default()
        };
        assert!(!format!("{args:?}").contains("s3cret-token"));
        let stored = crate::auth::StoredSecret {
            blob: Some(b"s3cret-token".to_vec()),
            ..Default::default()
        };
        assert!(!format!("{stored:?}").contains("115"), "{stored:?}");
    }

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    /// Collects the global flags each command below `cmd` does not take.
    fn collect_missing(
        cmd: &clap::Command,
        path: &str,
        globals: &[&str],
        missing: &mut Vec<String>,
    ) {
        for sub in cmd.get_subcommands().filter(|s| s.get_name() != "help") {
            let path = format!("{path} {}", sub.get_name());
            for long in globals {
                if !sub.get_arguments().any(|a| a.get_long() == Some(long)) {
                    missing.push(format!("{path} --{long}"));
                }
            }
            collect_missing(sub, &path, globals, missing);
        }
    }

    /// clap names an argument after its struct field, and a command's own
    /// argument sharing an id with a global one replaces it there: a
    /// `--field` stored in `fields` was how `transition --fields` came to be
    /// refused. Every global flag has to reach every command, at every depth.
    #[test]
    fn every_command_takes_every_global_flag() {
        let mut root = Cli::command();
        root.build();
        let globals: Vec<&str> = root
            .get_arguments()
            .filter(|a| a.is_global_set())
            .filter_map(|a| a.get_long())
            .collect();
        assert!(globals.contains(&"fields"), "{globals:?}");

        let mut missing = Vec::new();
        collect_missing(&root, "jired", &globals, &mut missing);
        assert!(missing.is_empty(), "global flags refused: {missing:?}");
    }

    #[test]
    fn global_flags_are_accepted_after_the_subcommand() {
        let cli = Cli::try_parse_from(["jired", "status", "--json", "--no-input"]).unwrap();
        assert!(cli.global.json);
        assert!(cli.global.no_input);
    }

    /// `--silent` lowers the log floor below the retry warnings; `-v` raises
    /// it, and clap refuses the pair, so the two never have to be reconciled.
    #[test]
    fn silence_takes_the_log_floor_below_the_retries() {
        assert_eq!(log_filter(0, false), "warn");
        assert_eq!(log_filter(0, true), "error");
        assert_eq!(log_filter(1, false), "info,jired=debug");
        assert_eq!(log_filter(2, false), "debug,jired=trace");
    }

    /// A command may be left out beside a flag about the binary, and only then.
    #[test]
    fn a_command_is_required_unless_the_binary_is_asked_about() {
        let kind = |argv: &[&str]| {
            let argv: Vec<OsString> = argv.iter().map(OsString::from).collect();
            parse(&argv).map_err(|e| e.kind())
        };
        for flag in ["--changelog", "--full-changelog", "--agents-help"] {
            assert!(kind(&["jired", flag]).is_ok(), "{flag}");
            assert!(kind(&["jired", "--json", flag]).is_ok(), "{flag}");
        }
        assert_eq!(
            kind(&["jired", "--json"]).unwrap_err(),
            clap::error::ErrorKind::MissingSubcommand
        );
        assert_eq!(
            kind(&["jired"]).unwrap_err(),
            clap::error::ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
        );
        assert_eq!(
            kind(&["jired", "--changelog", "--full-changelog"]).unwrap_err(),
            clap::error::ErrorKind::ArgumentConflict
        );
    }

    #[test]
    fn silent_and_verbose_cannot_be_asked_for_together() {
        assert!(Cli::try_parse_from(["jired", "pull", "--silent"]).is_ok());
        assert!(Cli::try_parse_from(["jired", "pull", "-v"]).is_ok());
        assert!(Cli::try_parse_from(["jired", "pull", "--silent", "-v"]).is_err());
    }

    #[test]
    fn token_flag_never_leaks_into_help() {
        let mut init = Cli::command();
        let init = init
            .find_subcommand_mut("init")
            .expect("init is a subcommand");
        let help = init.render_long_help().to_string();
        assert!(help.contains("--token"));
        assert!(
            !help.to_lowercase().contains("default: "),
            "no defaults echoed"
        );
    }

    /// Connection flags belong to the commands that act on them. Elsewhere they
    /// were accepted and silently ignored, which reads like switching servers.
    #[test]
    fn connection_flags_are_not_global() {
        let root = Cli::command().render_long_help().to_string();
        for flag in ["--token", "--email", "--auth ", "--deployment"] {
            assert!(
                !root.contains(flag),
                "{flag} should not be on every command's help"
            );
        }
        assert!(Cli::try_parse_from(["jired", "pull", "--token", "x"]).is_err());
        assert!(Cli::try_parse_from(["jired", "init", "--token", "x"]).is_ok());
    }

    /// The path a hint repeats is the subcommands', whatever flags sit
    /// between them.
    #[test]
    fn invoked_is_the_subcommand_path() {
        let path = |args: &[&str]| invoked(args.iter().map(std::ffi::OsString::from));
        assert_eq!(path(&["jired", "pull"]), ["pull"]);
        assert_eq!(
            path(&["jired", "--json", "role", "create", "QA", "-v"]),
            ["role", "create"]
        );
        assert_eq!(
            path(&["jired", "--no-such-flag"]),
            [] as [std::string::String; 0]
        );
    }

    /// What names one project or one server cannot go to every workspace.
    #[test]
    fn all_workspaces_refuses_what_names_one_project_or_server() {
        for argv in [
            &["jired", "fetch", "PROJ-1", "--all-workspaces"][..],
            &["jired", "fetch", "--issues", "PROJ-1", "--all-workspaces"],
            &["jired", "pull", "--jql", "x", "--all-workspaces"],
            &["jired", "pull", "--sprint", "s", "--all-workspaces"],
            &["jired", "pull", "--board", "b", "--all-workspaces"],
            &[
                "jired",
                "doctor",
                "--url",
                "https://x.example",
                "--all-workspaces",
            ],
            &["jired", "doctor", "--token", "t", "--all-workspaces"],
        ] {
            assert!(Cli::try_parse_from(argv).is_err(), "{argv:?} was accepted");
        }
        for argv in [
            &["jired", "pull", "--force", "--all-workspaces"][..],
            &["jired", "fetch", "--full", "--all-workspaces"],
            &["jired", "doctor", "--dry-run", "--all-workspaces"],
            &["jired", "init-agents", "--print", "--all-workspaces"],
            &["jired", "status", "--all", "--all-workspaces"],
        ] {
            assert!(Cli::try_parse_from(argv).is_ok(), "{argv:?} was refused");
        }
    }

    /// `jired pull PROJ-1` used to fail while `jired push PROJ-1` worked.
    #[test]
    fn issues_are_positional_everywhere() {
        for cmd in ["pull", "fetch", "push", "diff", "resolve"] {
            assert!(
                Cli::try_parse_from(["jired", cmd, "PROJ-1"]).is_ok(),
                "{cmd} should accept a positional issue"
            );
        }
    }

    /// The root help is where someone lands first; it should show the loop.
    #[test]
    fn root_help_carries_examples() {
        let help = Cli::command().render_long_help().to_string();
        assert!(help.contains("jired init"));
        assert!(help.contains("Examples:"));
    }
}
