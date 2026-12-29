//! `admin/roles.toml` — who holds each project role, in this project.
//!
//! One entry per role, listing its members as `user:NAME` and `group:NAME`:
//! the spellings `permission-scheme.toml` uses for the same people, so a line
//! can be copied between the two files. A role is named by its name; there is
//! no identity table, and a role renamed on the server is one key leaving the
//! file and another arriving.
//!
//! As in the scheme's file the comments are output only — a user's display
//! name beside them — and what identifies a membership is the pair of role and
//! member, so a file reformatted by hand is the same file.

use crate::doc::holders::{invalid as invalid_in, one_line, parse_sets, render_entry};
use crate::error::{JiredError, Result};
use std::collections::{BTreeMap, BTreeSet};
use toml_edit::DocumentMut;

pub const FILE_NAME: &str = "admin/roles.toml";

/// The file, as far as it means anything.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RolesDoc {
    /// Role name → its members. An empty set is a role nobody holds, which is
    /// not the same as a role that is absent.
    pub roles: BTreeMap<String, BTreeSet<String>>,
}

/// What the renderer writes as comments and the parser never reads.
#[derive(Debug, Clone, Default)]
pub struct Notes {
    pub project: String,
    /// Member string → who that is: `Jane D`.
    pub member_labels: BTreeMap<String, String>,
}

fn invalid(message: impl Into<String>) -> JiredError {
    invalid_in(FILE_NAME, message)
}

impl RolesDoc {
    pub fn parse(text: &str) -> Result<Self> {
        let doc: DocumentMut = text
            .parse()
            .map_err(|e: toml_edit::TomlError| invalid("not valid TOML").with_source(e))?;
        let mut roles = None;
        for (key, item) in doc.as_table() {
            match key {
                "roles" => roles = Some(item),
                other => {
                    return Err(invalid(format!(
                        "`{other}` is not part of the format: only `[roles]` is read"
                    )))
                }
            }
        }
        let table = roles
            .ok_or_else(|| invalid("there is no `[roles]` table"))?
            .as_table_like()
            .ok_or_else(|| invalid("`roles` must be a table, `[roles]`"))?;
        Ok(RolesDoc {
            roles: parse_sets(table, FILE_NAME)?,
        })
    }

    /// The file's text: the same roles always render to the same bytes, so a
    /// pull that changed nothing on the server changes nothing in the file.
    pub fn render(&self, notes: &Notes) -> String {
        let project = if notes.project.is_empty() {
            "this project"
        } else {
            notes.project.as_str()
        };
        let mut s = format!(
            "# Project roles of {} — written by `jired pull`, sent back by `jired push`.\n",
            one_line(project)
        );
        s.push_str(HEADER);
        s.push_str("\n[roles]\n");
        let mut first = true;
        for (role, members) in &self.roles {
            if !first {
                s.push('\n');
            }
            first = false;
            render_entry(&mut s, role, members, &|m| {
                notes.member_labels.get(m).cloned()
            });
        }
        s
    }

    /// Every (role, member) pair: what a membership is, as far as comparing
    /// two of these goes.
    pub fn memberships(&self) -> BTreeSet<(String, String)> {
        self.roles
            .iter()
            .flat_map(|(role, members)| members.iter().map(move |m| (role.clone(), m.clone())))
            .collect()
    }
}

const HEADER: &str = "#
# Each role lists who holds it in this project. Add a member to give them the
# role, remove one to take it away, and `ROLE = []` leaves it to nobody;
# `jired push admin/roles.toml --dry-run` shows the calls first.
#
# Members: group:NAME, user:USERNAME (an account id on Cloud). The comments
# here are jired's and are rewritten with the file: yours are not kept.
";

/// Whether a command-line argument names this file: its last two path
/// components are `admin` and `roles.toml`, whatever comes before them.
pub fn names_file(arg: &str) -> bool {
    let mut parts = arg.trim().rsplit(['/', '\\']);
    parts.next() == Some("roles.toml") && parts.next() == Some("admin")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Data Center fixture, as the milestone plan shows the file.
    const EXAMPLE: &str = r#"# Project roles of DC — written by `jired pull`, sent back by `jired push`.
#
# Each role lists who holds it in this project. Add a member to give them the
# role, remove one to take it away, and `ROLE = []` leaves it to nobody;
# `jired push admin/roles.toml --dry-run` shows the calls first.
#
# Members: group:NAME, user:USERNAME (an account id on Cloud). The comments
# here are jired's and are rewritten with the file: yours are not kept.

[roles]
Administrators = [
    "group:jira-administrators",
    "user:ilya",  # Ilya A
]

Developers = [
    "group:dc-ops",
    "user:jane",  # Jane D
]

"Service Desk Team" = []

Users = []
"#;

    fn example() -> (RolesDoc, Notes) {
        let mut doc = RolesDoc::default();
        for (role, members) in [
            (
                "Administrators",
                &["group:jira-administrators", "user:ilya"][..],
            ),
            ("Developers", &["group:dc-ops", "user:jane"]),
            ("Service Desk Team", &[]),
            ("Users", &[]),
        ] {
            doc.roles.insert(
                role.into(),
                members.iter().map(ToString::to_string).collect(),
            );
        }
        let notes = Notes {
            project: "DC".into(),
            member_labels: [("user:ilya", "Ilya A"), ("user:jane", "Jane D")]
                .into_iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        };
        (doc, notes)
    }

    #[test]
    fn the_example_renders_byte_for_byte() {
        let (doc, notes) = example();
        assert_eq!(doc.render(&notes), EXAMPLE);
        assert_eq!(doc.render(&notes), doc.render(&notes));
    }

    #[test]
    fn what_renders_parses_back_to_the_same_roles() {
        let (mut doc, notes) = example();
        doc.roles.insert(
            "Équipe \"support\" niveau 2".into(),
            BTreeSet::from(["group:qa".to_string()]),
        );
        assert_eq!(RolesDoc::parse(&doc.render(&notes)).unwrap(), doc);
        assert_eq!(RolesDoc::parse(EXAMPLE).unwrap(), example().0);
    }

    #[test]
    fn the_mention_form_is_read_as_the_id_it_carries() {
        let doc = RolesDoc::parse("[roles]\nDevelopers = [\"user:@[Jane D](jane)\"]\n").unwrap();
        assert_eq!(
            doc.memberships(),
            BTreeSet::from([("Developers".to_string(), "user:jane".to_string())])
        );
    }

    #[test]
    fn each_structural_error_names_what_is_wrong() {
        for (text, says) in [
            ("[roles\n", "not valid TOML"),
            (
                "[roles]\nUsers = []\n[scheme]\nid = \"1\"\n",
                "`scheme` is not part",
            ),
            ("# nothing\n", "no `[roles]`"),
            ("roles = 1\n", "must be a table"),
            ("[roles]\nUsers = \"group:qa\"\n", "`Users` must be a list"),
            ("[roles]\nUsers = [1]\n", "`Users` must be a list"),
            ("[roles]\nUsers = [\"  \"]\n", "empty holder"),
        ] {
            let err = RolesDoc::parse(text).unwrap_err();
            assert!(err.message.starts_with(FILE_NAME), "{}", err.message);
            assert!(err.message.contains(says), "{text:?}: {}", err.message);
        }
    }

    #[test]
    fn the_file_is_named_by_its_folder_and_its_name() {
        for yes in [
            "admin/roles.toml",
            "./admin/roles.toml",
            "/ws/admin/roles.toml",
        ] {
            assert!(names_file(yes), "{yes}");
        }
        for no in [
            "roles.toml",
            "DC-77",
            "admin/roles.toml.bak",
            "permission-scheme.toml",
        ] {
            assert!(!names_file(no), "{no}");
        }
    }
}
