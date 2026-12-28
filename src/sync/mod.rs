//! Sync engine: fetch, merge, diff, push [M1.8, M2].

pub mod attachments;
pub mod diff;
pub mod fetch;
pub mod group;
pub mod holders;
pub mod merge;
pub mod permissions;
pub mod progress;
pub mod pull;
pub mod push;
pub mod render;
pub mod reset;
pub mod roles;
pub mod screen;
pub mod screen_files;
pub mod status;

use crate::api::{JiraApi, Markup};
use crate::context::Context;
use crate::error::Result;
use crate::project::Projector;
use crate::store::session::{Account, SessionStore};
use crate::store::state::StateStore;

/// The handles every sync command needs, opened once.
pub struct Engine {
    pub state: StateStore,
    pub projector: Projector,
    pub account: Account,
    /// `ignored_custom_fields` as configured — ids or names, resolved against
    /// the instance's field metadata by [`Engine::field_map`].
    pub ignored_custom_fields: Vec<String>,
    /// `checklist.field`, resolved the same way and for the same reason.
    pub checklist_field: Option<String>,
}

impl Engine {
    pub fn open(ctx: &mut Context) -> Result<Self> {
        let session = SessionStore::open(&ctx.workspace)?;
        let account = session.require_account()?;
        let engine = Self {
            state: StateStore::open(&ctx.workspace)?,
            projector: Projector::new(ctx.workspace.root()),
            account,
            ignored_custom_fields: ctx.resolver.resolve_list("ignored_custom_fields")?,
            checklist_field: ctx.resolver.resolve_value("checklist.field")?,
        };
        engine.adopt_new_issue_files()?;
        Ok(engine)
    }

    /// Give every `NEW-` file on disk a row. A locally created issue exists
    /// only as its file and its row, so after `state.db` was rebuilt, as its
    /// own hints suggest, `status` and `push` iterate rows and never saw it,
    /// and `push NEW-1` said it was not in the workspace.
    fn adopt_new_issue_files(&self) -> Result<()> {
        let Ok(files) = self.projector.scan() else {
            return Ok(());
        };
        for (key, file) in files.range("NEW-".to_string()..) {
            if !key.starts_with("NEW-") {
                break;
            }
            self.state.adopt_new_issue(key, &file.relative)?;
        }
        Ok(())
    }

    pub fn markup(&self) -> Markup {
        self.account.deployment.markup()
    }

    /// Field definitions cached by the last fetch, plus this workspace's
    /// ignore list resolved against them.
    ///
    /// Every path that re-parses a stored snapshot must use this, or
    /// instance-specific custom fields decay into unmapped `custom:` entries
    /// and ignored ones come back.
    pub fn field_map(&self) -> Result<crate::api::normalize::FieldMap> {
        let mut map = self.state.field_map()?;
        map.ignore(&self.ignored_custom_fields);
        if let Some(field) = &self.checklist_field {
            map.set_checklist_text(field);
        }
        Ok(map)
    }

    pub fn base_url(&self) -> &str {
        &self.account.base_url
    }

    pub fn client(&self, ctx: &mut Context) -> Result<Box<dyn JiraApi>> {
        ctx.client_for(&self.account)
    }
}

/// The `NEW-` file of an issue a push created and did not finish, when `row`
/// is one: the server's key, no base, and a file that is still the `NEW-` one,
/// because the push stopped between the create and the rebuilt file.
///
/// Every command that meets such a row has to leave that file to the push that
/// finishes it. A pull that wrote the issue a second file, beside it, left the
/// `NEW-` one belonging to no row — and so adopted as a new issue, which the
/// next push created a second time.
pub fn unfinished_create<'a>(
    row: &crate::store::state::IssueRow,
    files: &'a std::collections::BTreeMap<String, crate::project::FoundFile>,
) -> Option<&'a crate::project::FoundFile> {
    if row.base.is_some() || row.key.starts_with("NEW-") {
        return None;
    }
    let temp_key = crate::project::naming::key_from_file_name(row.file_path.as_deref()?)?;
    match temp_key.starts_with("NEW-") {
        true => files.get(&temp_key),
        false => None,
    }
}

/// Refuse a file whose `key:` or `id:` no longer names the issue it is.
///
/// Both identify the issue, and an edit to either is a hard error
/// (architecture.md): read as anything else it pointed jired at another
/// issue's row — `doctor` renamed the file after the new key and repointed the
/// database at it — while `status` said there was nothing to push.
pub fn check_identity(key: &str, id: &str, working: &crate::doc::Frontmatter) -> Result<()> {
    let id_edited = !working.id.is_empty() && !id.is_empty() && working.id != id;
    if working.key == key && !id_edited {
        return Ok(());
    }
    let (field, was, now) = match working.key == key {
        true => ("id", id, working.id.as_str()),
        false => ("key", key, working.key.as_str()),
    };
    Err(crate::error::JiredError::usage(format!(
        "{key}: the file's `{field}:` was edited to `{now}`, and it identifies the issue"
    ))
    .with_detail("issue", key.to_string())
    .with_detail("field", field)
    .with_hint(format!(
        "put back `{field}: {was}`; to work on another issue, `jired pull` it into its own file"
    )))
}

/// Escape a value for use inside a double-quoted JQL literal.
pub fn jql_quote(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jql_literals_are_escaped() {
        assert_eq!(jql_quote("Sprint 42"), "\"Sprint 42\"");
        assert_eq!(jql_quote(r#"say "hi""#), r#""say \"hi\"""#);
        assert_eq!(jql_quote(r"back\slash"), r#""back\\slash""#);
    }
}
