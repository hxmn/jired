//! What `permission-scheme.toml` and `admin/roles.toml` share: a table of keys,
//! each listing a set of holders, written one holder per line.
//!
//! A holder is a type and, after the first `:`, what it names —
//! `group:dc-ops`, `user:jane` — spelled the same in both files, so that a line
//! can be copied from one to the other and mean the same person.

use crate::error::{JiredError, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// A file that does not parse, with the way out that every one of these files
/// has: fix it, or let a pull write it again.
pub(crate) fn invalid(file: &str, message: impl Into<String>) -> JiredError {
    JiredError::usage(format!("{file}: {}", message.into()))
        .with_detail("file", file.to_string())
        .with_hint("fix the file, or delete it and run `jired pull` to write it again")
}

/// A TOML table of `key = [strings]` as key → set, each string normalised.
///
/// A key listing nothing is kept, with an empty set: "nobody holds it" is not
/// the same as a key that is absent.
pub(crate) fn parse_sets(
    table: &dyn toml_edit::TableLike,
    file: &str,
) -> Result<BTreeMap<String, BTreeSet<String>>> {
    let mut out = BTreeMap::new();
    for (key, item) in table.iter() {
        let wrong = || {
            invalid(
                file,
                format!(
                    "`{key}` must be a list of holders, such as `{key} = [\"group:qa\"]`, \
                     or `{key} = []` for nobody"
                ),
            )
        };
        let array = item.as_array().ok_or_else(wrong)?;
        let mut holders = BTreeSet::new();
        for value in array {
            let holder = normalise(value.as_str().ok_or_else(wrong)?);
            if holder.is_empty() {
                return Err(invalid(file, format!("`{key}` lists an empty holder")));
            }
            holders.insert(holder);
        }
        out.insert(key.to_string(), holders);
    }
    Ok(out)
}

/// One entry, rendered: `KEY = []`, or one holder per line with the label a
/// holder has — a user's display name — as a comment beside it.
pub(crate) fn render_entry(
    out: &mut String,
    key: &str,
    holders: &BTreeSet<String>,
    label: &dyn Fn(&str) -> Option<String>,
) {
    let key = bare_or_quoted(key);
    if holders.is_empty() {
        let _ = writeln!(out, "{key} = []");
        return;
    }
    let _ = writeln!(out, "{key} = [");
    for holder in holders {
        let _ = write!(out, "    {},", quote(holder));
        if let Some(label) = label(holder) {
            let _ = write!(out, "  # {}", one_line(&label));
        }
        out.push('\n');
    }
    out.push_str("]\n");
}

/// A holder as it is compared: trimmed, and a user in the mention form
/// `jired users` prints taken down to the id it carries.
pub(crate) fn normalise(holder: &str) -> String {
    let holder = holder.trim();
    match split_holder(holder) {
        ("user", Some(rest)) => match crate::value::parse_user(rest) {
            Some(id) => format!("user:{id}"),
            None => "user:".to_string(),
        },
        _ => holder.to_string(),
    }
}

/// `("group", Some("dc-ops"))`. Split at the first `:` only: a group's name
/// may have one in it, and the type never does.
pub fn split_holder(holder: &str) -> (&str, Option<&str>) {
    match holder.split_once(':') {
        Some((kind, parameter)) => (kind, Some(parameter)),
        None => (holder, None),
    }
}

/// A comment is one line; a name with a newline in it would end it.
pub(crate) fn one_line(text: &str) -> String {
    text.replace(['\r', '\n'], " ")
}

pub(crate) fn bare_or_quoted(key: &str) -> String {
    let bare = !key.is_empty()
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if bare {
        key.to_string()
    } else {
        quote(key)
    }
}

/// A TOML basic string.
pub(crate) fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                let _ = write!(out, "\\u{:04X}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_of_lists_parses_to_sets_with_mentions_normalised() {
        let doc: toml_edit::DocumentMut =
            "[t]\nA = [\"user:@[Jane D](jane)\", \" group:qa \"]\nB = []\n"
                .parse()
                .unwrap();
        let sets = parse_sets(doc["t"].as_table_like().unwrap(), "f.toml").unwrap();
        assert_eq!(
            sets["A"],
            BTreeSet::from(["group:qa".to_string(), "user:jane".to_string()])
        );
        assert!(sets["B"].is_empty());
    }

    #[test]
    fn a_value_that_is_not_a_list_of_strings_names_the_file_and_the_key() {
        let doc: toml_edit::DocumentMut = "[t]\nA = \"group:qa\"\n".parse().unwrap();
        let err = parse_sets(doc["t"].as_table_like().unwrap(), "f.toml").unwrap_err();
        assert!(err.message.starts_with("f.toml: `A`"), "{}", err.message);
    }

    #[test]
    fn an_entry_renders_one_holder_per_line_with_its_label() {
        let mut s = String::new();
        let holders = BTreeSet::from(["user:jane".to_string(), "group:qa".to_string()]);
        render_entry(&mut s, "Service Desk", &holders, &|h| {
            (h == "user:jane").then(|| "Jane D".to_string())
        });
        assert_eq!(
            s,
            "\"Service Desk\" = [\n    \"group:qa\",\n    \"user:jane\",  # Jane D\n]\n"
        );
        let mut empty = String::new();
        render_entry(&mut empty, "Users", &BTreeSet::new(), &|_| None);
        assert_eq!(empty, "Users = []\n");
    }
}
