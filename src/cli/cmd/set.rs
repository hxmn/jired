//! `jired set` — write any editable field on any number of issues.
//!
//! The general form of `assign`, `label` and `sprint add`: those three are worth
//! their own spelling because they are what people do most, but a flag per field
//! does not scale to `components`, `story_points` and an instance's own custom
//! fields. Without this, setting one of those across six issues meant a script
//! rewriting jired's YAML by hand — the caller parsing the file format, which
//! breaks the first time the format moves.
//!
//! Staged like the rest: the file is written, `status` and `diff` show it,
//! `push` sends it — or `--push` does, now.

use crate::cli::cmd::stage::{self, Wording};
use crate::cli::context::Context;
use crate::cli::GlobalArgs;
use crate::error::{ExitCode, JiredError, Result};
use crate::json::Out;
use clap::Args;

#[derive(Args, Debug, Clone, Default)]
pub struct SetArgs {
    /// Field to write: a frontmatter name, or a `customfield_*` id
    #[arg(long, value_name = "FIELD", required = true)]
    pub field: String,

    /// The value; empty clears the field. A list takes commas: `a,b`
    #[arg(
        long,
        value_name = "VALUE",
        required = true,
        allow_hyphen_values = true
    )]
    pub value: String,

    /// Issues to write it on: keys, or paths to their files
    #[arg(value_name = "ISSUES", required = true, value_delimiter = ',')]
    pub issues: Vec<String>,

    /// Apply immediately instead of leaving the change staged
    #[arg(long)]
    pub push: bool,
    #[command(flatten)]
    pub notify: crate::cli::cmd::edit::NotifyArg,

    /// Show the API calls a push would make, send nothing, and leave the
    /// files as they were
    #[arg(long)]
    pub dry_run: bool,
}

/// `a,b` as the list it says, for a custom field whose schema takes several.
///
/// `--help` promises "a list takes commas", and the built-in list fields kept
/// it; a custom one stored `red,blue` as one value, which a multi-select and a
/// checkbox field refused with a 400 and a labels field took as one label with
/// a comma in it. A value already written as JSON is left as it was.
fn list_if_many(value: &str, meta: Option<&crate::api::FieldMeta>) -> String {
    let many = meta.is_some_and(|m| m.schema_type.as_deref() == Some("array"));
    if !many || value.is_empty() || serde_json::from_str::<serde_json::Value>(value).is_ok() {
        return value.to_string();
    }
    let items: Vec<&str> = value
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    serde_json::to_string(&items).expect("strings serialize")
}

pub fn run(g: &GlobalArgs, args: &SetArgs, out: Out) -> Result<ExitCode> {
    let field = args.field.trim().to_string();
    // Both checks happen before a single file is opened: a name nobody can
    // write is a mistake about the command, not about one of the issues, and
    // finding out on the fourth file would leave three already edited.
    //
    // Identity first, because `key` would otherwise fall through to the
    // catch-all and be reported as unknown when the truth is that it is known
    // and refused.
    if crate::doc::frontmatter::is_identity(&field) {
        return Err(
            JiredError::usage(format!("`{field}` identifies the issue and cannot be set"))
                .with_hint("`jired create` makes an issue; `key` and `id` are the server's"),
        );
    }
    crate::doc::Frontmatter::default().set_field(&field, &args.value)?;

    let mut ctx = Context::open(g, out)?;
    ctx.lock()?;
    let engine = crate::sync::Engine::open(&mut ctx)?;
    // A story-point field named by its id is `story_points:`, the only place
    // the file keeps it; a `custom:` copy would never be sent.
    let field = match engine.field_map()?.story_points.contains(&field) {
        true => "story_points".to_string(),
        false => field,
    };
    let value = list_if_many(
        args.value.trim(),
        engine.state.field_meta_by_id()?.get(&field),
    );
    drop(engine);
    let (name, value) = (field.clone(), value);
    let staged = stage::stage(&mut ctx, &args.issues, out, move |doc| {
        doc.frontmatter.set_field(&name, &value)
    })?;

    let shown = match args.value.trim() {
        "" => format!("`{field}` cleared"),
        v => format!("`{field}` = `{v}`"),
    };
    let outcome = stage::finish(
        &mut ctx,
        staged,
        &Wording {
            what: &shown,
            verb: "set",
            already: &format!("already has {shown}"),
        },
        stage::Sending {
            push: args.push,
            dry_run: args.dry_run,
            quiet: args.notify.no_notify,
        },
        out,
        serde_json::json!({ "field": field, "value": args.value }),
    )?;
    out.emit("set", &outcome.doc);
    Ok(outcome.exit)
}
