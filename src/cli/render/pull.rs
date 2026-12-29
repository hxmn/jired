//! How `pull`'s report reads on a terminal.

use crate::json::Out;
use crate::sync::pull::PullReport;

impl PullReport {
    #[expect(
        clippy::too_many_lines,
        reason = "one case after another, over the same state"
    )]
    pub fn render(&self, out: Out) {
        if let Some(f) = &self.fetched {
            out.say(format!(
                "fetched {} issue(s) from the server, {} changed",
                f.fetched, f.changed
            ));
        }
        let width = self.key_width();
        let named = |key: &str, summary: &Option<String>, rest: Option<String>| {
            issue(key, summary.as_deref(), width, rest.as_deref())
        };
        for c in &self.created {
            out.say(format!("  new       {}", named(&c.key, &c.summary, None)));
        }
        for c in &self.updated {
            if c.changes.is_empty() {
                let fields = format!("[{}]", c.fields.join(", "));
                out.say(format!(
                    "  updated   {}",
                    named(&c.key, &c.summary, Some(fields))
                ));
                continue;
            }
            out.say(format!("  updated   {}", named(&c.key, &c.summary, None)));
            for change in &c.changes {
                out.say(format!(
                    "              {:<18} {}",
                    change.title(),
                    change.describe()
                ));
            }
        }
        for r in &self.renamed {
            let paths = format!("{} → {}", r.from, r.to);
            out.say(format!("  renamed   {}", named(&r.key, &None, Some(paths))));
        }
        if let Some(s) = &self.permission_scheme {
            let verb = match s.outcome {
                "created" => "new      ",
                "updated" => "updated  ",
                _ => "",
            };
            if !verb.is_empty() {
                out.say(format!(
                    "  {verb} {}  {}",
                    crate::style::out(crate::style::CYAN, &s.file),
                    s.scheme.name
                ));
                let width = s
                    .added
                    .iter()
                    .chain(&s.removed)
                    .map(|c| c.permission.len())
                    .max()
                    .unwrap_or(0);
                for (sign, list) in [("+", &s.added), ("-", &s.removed)] {
                    for c in list {
                        out.say(format!(
                            "              {sign} {:<width$}  {}",
                            c.permission, c.holder
                        ));
                    }
                }
            }
        }
        if let Some(r) = &self.project_roles {
            let verb = match r.outcome {
                "created" => "new      ",
                "updated" => "updated  ",
                _ => "",
            };
            if !verb.is_empty() {
                out.say(format!(
                    "  {verb} {}",
                    crate::style::out(crate::style::CYAN, &r.file)
                ));
                let width = r
                    .added
                    .iter()
                    .chain(&r.removed)
                    .map(|c| c.role.len())
                    .max()
                    .unwrap_or(0);
                for (sign, list) in [("+", &r.added), ("-", &r.removed)] {
                    for c in list {
                        out.say(format!(
                            "              {sign} {:<width$}  {}",
                            c.role, c.member
                        ));
                    }
                }
            }
        }
        if let Some(sc) = &self.project_screens {
            let lines = std::iter::once((crate::doc::screens::SCHEME_FILE, sc.scheme))
                .chain(sc.screens.iter().map(|s| (s.file.as_str(), s.outcome)));
            for (file, outcome) in lines {
                let verb = match outcome {
                    "created" => "new      ",
                    "updated" => "updated  ",
                    "renamed" => "renamed  ",
                    "deleted" => "deleted  ",
                    _ => continue,
                };
                out.say(format!(
                    "  {verb} {}",
                    crate::style::out(crate::style::CYAN, file)
                ));
            }
        }
        for w in &self.warnings {
            out.say(crate::style::out(
                crate::style::YELLOW,
                format!("  warning   {w}"),
            ));
        }
        for f in &self.failed {
            out.say(crate::style::out(
                crate::style::RED,
                format!("  failed    {}", named(&f.key, &f.summary, None)),
            ));
            out.say(crate::style::out(
                crate::style::RED,
                format!("              {}", f.error),
            ));
        }
        for d in &self.deleted {
            let why = "(no longer in scope)".to_string();
            out.say(format!(
                "  gone      {}",
                named(&d.key, &d.summary, Some(why))
            ));
        }
        let side = match self.strategy.as_str() {
            "ours" => "kept the local copy",
            _ => "took the server's copy",
        };
        for d in &self.decided {
            let how = format!("[{}] — {side}", d.fields.join(", "));
            out.say(format!(
                "  decided   {}",
                named(&d.key, &d.summary, Some(how))
            ));
        }
        if self.conflicts.is_empty() {
            let failed = match self.failed.len() {
                0 => String::new(),
                n => format!(", {n} failed"),
            };
            out.say(format!(
                "{} new, {} updated, {} unchanged{failed}",
                self.created.len(),
                self.updated.len(),
                self.unchanged
            ));
            if !self.failed.is_empty() {
                out.hint("a failed issue was left as it was; the next pull tries it again");
            }
            if self.dry_run {
                out.say("dry run — no files were written");
            }
            return;
        }

        // `merge` writes despite the conflict, so do not claim otherwise (ADR-0065).
        let wrote_markers = self.strategy == "merge";
        out.say(crate::style::out(
            crate::style::RED,
            format!(
                "{} conflicting issue(s); {}",
                self.conflicts.len(),
                if wrote_markers {
                    "conflict markers were written into the files"
                } else {
                    "nothing was written"
                }
            ),
        ));
        for c in &self.conflicts {
            let fields = format!("[{}]", c.fields.join(", "));
            out.say(format!(
                "  conflict  {}",
                named(&c.key, &c.summary, Some(fields))
            ));
        }
        if wrote_markers {
            out.hint("edit the <<<<<<< ======= >>>>>>> regions, then \"jired resolve --done\"");
        } else {
            out.hint("use \"jired pull --strategy merge\" to write conflict markers");
            out.hint("or \"jired resolve --ours\" / \"--theirs\" to take one side");
        }
    }
}

impl PullReport {
    /// The widest key the report lists, which every key is padded to.
    fn key_width(&self) -> usize {
        let changes = [&self.created, &self.updated, &self.deleted];
        let conflicts = [&self.conflicts, &self.decided];
        changes
            .into_iter()
            .flatten()
            .map(|c| c.key.len())
            .chain(conflicts.into_iter().flatten().map(|c| c.key.len()))
            .chain(self.renamed.iter().map(|r| r.key.len()))
            .chain(self.failed.iter().map(|f| f.key.len()))
            .max()
            .unwrap_or(0)
    }
}

/// The issue a line is about: its key, what it is called, and whatever the
/// line has to add.
///
/// The key is padded so that the summaries of a report start in one column,
/// and only when something follows it: a key that ends its line ends it.
fn issue(key: &str, summary: Option<&str>, width: usize, rest: Option<&str>) -> String {
    let after: Vec<&str> = summary
        .filter(|s| !s.is_empty())
        .into_iter()
        .chain(rest)
        .collect();
    if after.is_empty() {
        return key.to_string();
    }
    format!("{key:<width$}  {}", after.join("  "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_followed_by_what_the_issue_is_called() {
        assert_eq!(
            issue("PROJ-7", Some("Fix login flow"), 8, None),
            "PROJ-7    Fix login flow"
        );
        assert_eq!(
            issue("PROJ-142", Some("Rotate the key"), 8, Some("[labels]")),
            "PROJ-142  Rotate the key  [labels]"
        );
    }

    /// A snapshot with no summary leaves the line as it was before there
    /// were summaries on it, with no gap where one would have been.
    #[test]
    fn an_issue_with_no_summary_is_its_key_and_the_rest() {
        assert_eq!(issue("PROJ-7", None, 8, None), "PROJ-7");
        assert_eq!(issue("PROJ-7", Some(""), 8, None), "PROJ-7");
        assert_eq!(
            issue("PROJ-7", None, 8, Some("[labels]")),
            "PROJ-7    [labels]"
        );
    }
}
