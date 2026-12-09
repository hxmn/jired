//! `jired schema` — print the JSON Schemas agents validate against [M5.1].

use crate::error::{ExitCode, JiredError, Result};
use crate::json::Out;
use clap::Args;

#[derive(Args, Debug)]
pub struct SchemaArgs {
    /// Schema to print (omit to list all)
    #[arg(value_parser = name_parser())]
    pub name: Option<String>,
}

/// Every schema name, so `--help` and shell completion list them.
fn name_parser() -> clap::builder::PossibleValuesParser {
    clap::builder::PossibleValuesParser::new(SCHEMAS.iter().map(|(n, _)| *n))
}

/// Embedded schema documents, keyed by their `jired/<name>/1` tag.
pub const SCHEMAS: &[(&str, &str)] = &[
    ("assign", include_str!("../../../schemas/assign.json")),
    ("attach", include_str!("../../../schemas/attach.json")),
    (
        "attachments",
        include_str!("../../../schemas/attachments.json"),
    ),
    (
        "attachments-pull",
        include_str!("../../../schemas/attachments-pull.json"),
    ),
    (
        "attachments-prune",
        include_str!("../../../schemas/attachments-prune.json"),
    ),
    ("boards", include_str!("../../../schemas/boards.json")),
    ("clean", include_str!("../../../schemas/clean.json")),
    ("comment", include_str!("../../../schemas/comment.json")),
    ("config", include_str!("../../../schemas/config.json")),
    (
        "config-list",
        include_str!("../../../schemas/config-list.json"),
    ),
    ("create", include_str!("../../../schemas/create.json")),
    ("diff", include_str!("../../../schemas/diff.json")),
    ("edit", include_str!("../../../schemas/edit.json")),
    ("doctor", include_str!("../../../schemas/doctor.json")),
    ("error", include_str!("../../../schemas/error.json")),
    ("fetch", include_str!("../../../schemas/fetch.json")),
    ("fields", include_str!("../../../schemas/fields.json")),
    ("filter", include_str!("../../../schemas/filter.json")),
    (
        "filter-create",
        include_str!("../../../schemas/filter-create.json"),
    ),
    (
        "filter-delete",
        include_str!("../../../schemas/filter-delete.json"),
    ),
    (
        "filter-update",
        include_str!("../../../schemas/filter-update.json"),
    ),
    ("filters", include_str!("../../../schemas/filters.json")),
    ("group", include_str!("../../../schemas/group.json")),
    (
        "group-create",
        include_str!("../../../schemas/group-create.json"),
    ),
    (
        "group-delete",
        include_str!("../../../schemas/group-delete.json"),
    ),
    (
        "group-update",
        include_str!("../../../schemas/group-update.json"),
    ),
    ("groups", include_str!("../../../schemas/groups.json")),
    (
        "fetch-spec",
        include_str!("../../../schemas/fetch-spec.json"),
    ),
    (
        "frontmatter",
        include_str!("../../../schemas/frontmatter.json"),
    ),
    ("init", include_str!("../../../schemas/init.json")),
    (
        "issue-types",
        include_str!("../../../schemas/issue-types.json"),
    ),
    (
        "init-agents",
        include_str!("../../../schemas/init-agents.json"),
    ),
    ("label", include_str!("../../../schemas/label.json")),
    ("link", include_str!("../../../schemas/link.json")),
    (
        "link-types",
        include_str!("../../../schemas/link-types.json"),
    ),
    ("list", include_str!("../../../schemas/list.json")),
    ("log", include_str!("../../../schemas/log.json")),
    ("log-field", include_str!("../../../schemas/log-field.json")),
    ("logwork", include_str!("../../../schemas/logwork.json")),
    ("open", include_str!("../../../schemas/open.json")),
    ("parent", include_str!("../../../schemas/parent.json")),
    (
        "priorities",
        include_str!("../../../schemas/priorities.json"),
    ),
    ("projects", include_str!("../../../schemas/projects.json")),
    (
        "permission-scheme",
        include_str!("../../../schemas/permission-scheme.json"),
    ),
    (
        "permission-scheme-assign",
        include_str!("../../../schemas/permission-scheme-assign.json"),
    ),
    (
        "permission-scheme-create",
        include_str!("../../../schemas/permission-scheme-create.json"),
    ),
    (
        "permission-scheme-delete",
        include_str!("../../../schemas/permission-scheme-delete.json"),
    ),
    (
        "permission-scheme-update",
        include_str!("../../../schemas/permission-scheme-update.json"),
    ),
    (
        "permission-schemes",
        include_str!("../../../schemas/permission-schemes.json"),
    ),
    ("pull", include_str!("../../../schemas/pull.json")),
    ("push", include_str!("../../../schemas/push.json")),
    (
        "report-issues",
        include_str!("../../../schemas/report-issues.json"),
    ),
    (
        "report-time",
        include_str!("../../../schemas/report-time.json"),
    ),
    (
        "release-create",
        include_str!("../../../schemas/release-create.json"),
    ),
    (
        "release-ship",
        include_str!("../../../schemas/release-ship.json"),
    ),
    (
        "release-update",
        include_str!("../../../schemas/release-update.json"),
    ),
    ("releases", include_str!("../../../schemas/releases.json")),
    ("reset", include_str!("../../../schemas/reset.json")),
    (
        "resolutions",
        include_str!("../../../schemas/resolutions.json"),
    ),
    ("resolve", include_str!("../../../schemas/resolve.json")),
    (
        "role-create",
        include_str!("../../../schemas/role-create.json"),
    ),
    (
        "role-delete",
        include_str!("../../../schemas/role-delete.json"),
    ),
    (
        "role-update",
        include_str!("../../../schemas/role-update.json"),
    ),
    ("roles", include_str!("../../../schemas/roles.json")),
    ("schema", include_str!("../../../schemas/schema.json")),
    ("schemas", include_str!("../../../schemas/schemas.json")),
    ("search", include_str!("../../../schemas/search.json")),
    (
        "search-count",
        include_str!("../../../schemas/search-count.json"),
    ),
    ("set", include_str!("../../../schemas/set.json")),
    (
        "sprint-close",
        include_str!("../../../schemas/sprint-close.json"),
    ),
    (
        "sprint-create",
        include_str!("../../../schemas/sprint-create.json"),
    ),
    (
        "sprint-move",
        include_str!("../../../schemas/sprint-move.json"),
    ),
    (
        "sprint-update",
        include_str!("../../../schemas/sprint-update.json"),
    ),
    ("show", include_str!("../../../schemas/show.json")),
    ("sprints", include_str!("../../../schemas/sprints.json")),
    ("status", include_str!("../../../schemas/status.json")),
    ("statuses", include_str!("../../../schemas/statuses.json")),
    (
        "transition",
        include_str!("../../../schemas/transition.json"),
    ),
    (
        "transitions",
        include_str!("../../../schemas/transitions.json"),
    ),
    ("user", include_str!("../../../schemas/user.json")),
    (
        "user-create",
        include_str!("../../../schemas/user-create.json"),
    ),
    (
        "user-delete",
        include_str!("../../../schemas/user-delete.json"),
    ),
    (
        "user-search",
        include_str!("../../../schemas/user-search.json"),
    ),
    (
        "user-update",
        include_str!("../../../schemas/user-update.json"),
    ),
    ("users", include_str!("../../../schemas/users.json")),
    ("version", include_str!("../../../schemas/version.json")),
    ("watch", include_str!("../../../schemas/watch.json")),
    ("whoami", include_str!("../../../schemas/whoami.json")),
    (
        "workspaces-run",
        include_str!("../../../schemas/workspaces-run.json"),
    ),
];

pub fn get(name: &str) -> Option<&'static str> {
    SCHEMAS.iter().find(|(n, _)| *n == name).map(|(_, s)| *s)
}

pub fn run(args: &SchemaArgs, out: Out) -> Result<ExitCode> {
    match &args.name {
        Some(name) => {
            let text = get(name).ok_or_else(|| {
                JiredError::usage(format!("unknown schema `{name}`"))
                    .with_detail("name", name.clone())
                    .with_hint(format!(
                        "available: {}",
                        SCHEMAS
                            .iter()
                            .map(|(n, _)| *n)
                            .collect::<Vec<_>>()
                            .join(", ")
                    ))
            })?;
            // A document in `--json` mode like every other command's: printed
            // with `say`, which `--json` silences, it was zero bytes and exit 0.
            out.say(text);
            out.emit(
                "schema",
                &serde_json::json!({
                    "name": name,
                    "document": serde_json::from_str::<serde_json::Value>(text)?,
                }),
            );
        }
        None => {
            let all: serde_json::Map<String, serde_json::Value> = SCHEMAS
                .iter()
                .map(|(n, s)| {
                    (
                        n.to_string(),
                        serde_json::from_str(s).unwrap_or(serde_json::Value::Null),
                    )
                })
                .collect();
            for (name, _) in SCHEMAS {
                out.say(name);
            }
            // Through the emitter, so `--fields` applies and the contract test
            // sees it.
            out.emit("schemas", &serde_json::json!({ "schemas": all }));
        }
    }
    Ok(ExitCode::Success)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_embedded_schema_is_valid_json_schema() {
        for (name, text) in SCHEMAS {
            let value: serde_json::Value = serde_json::from_str(text)
                .unwrap_or_else(|e| panic!("schema {name} is not valid JSON: {e}"));
            jsonschema::validator_for(&value)
                .unwrap_or_else(|e| panic!("schema {name} is not a valid JSON Schema: {e}"));
            assert_eq!(
                value["$id"].as_str(),
                Some(format!("jired/{name}/1").as_str()),
                "schema {name} has a mismatched $id"
            );
        }
    }
}
