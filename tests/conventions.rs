//! `docs/CONVENTIONS.md`, as far as a machine can check it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: impl AsRef<Path>) -> String {
    std::fs::read_to_string(repo().join(path)).unwrap()
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, out);
        } else {
            out.push(path);
        }
    }
}

fn rust_sources() -> Vec<Source> {
    let mut paths = vec![repo().join("build.rs")];
    walk(&repo().join("src"), &mut paths);
    walk(&repo().join("tests"), &mut paths);
    paths.retain(|p| p.extension().is_some_and(|e| e == "rs"));
    assert!(paths.len() > 100, "the source tree moved");
    paths.iter().map(|p| Source::parse(p)).collect()
}

struct Source {
    name: String,
    /// Each line with its comments and the contents of its strings removed.
    code: Vec<String>,
    /// Plain `//` and `/*` comments by line, and whether code precedes each.
    comments: Vec<(usize, String, bool)>,
}

impl Source {
    fn parse(path: &Path) -> Self {
        let name = path.strip_prefix(repo()).unwrap().display().to_string();
        let text = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        Self::scan(name, &text)
    }

    fn scan(name: String, text: &str) -> Self {
        let chars: Vec<char> = text.chars().collect();
        let mut code = vec![String::new()];
        let mut comments = Vec::new();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            let end = match c {
                '/' if chars.get(i + 1) == Some(&'/') => {
                    let end = find(&chars, i, |c| c == '\n');
                    let comment: String = chars[i..end].iter().collect();
                    let is_doc = comment.starts_with("//!")
                        || (comment.starts_with("///") && !comment.starts_with("////"));
                    if !is_doc {
                        let line = code.last().unwrap();
                        comments.push((code.len(), comment, !line.trim().is_empty()));
                    }
                    end
                }
                '/' if chars.get(i + 1) == Some(&'*') => {
                    comments.push((code.len(), "/*".into(), false));
                    let close = (i + 2..chars.len()).find(|&j| chars[j..].starts_with(&['*', '/']));
                    close.map_or(chars.len(), |j| j + 2)
                }
                '"' => string_end(&chars, i),
                'r' if !code.last().unwrap().ends_with(is_word) || ends_with_byte_prefix(&code) => {
                    let quote = find(&chars, i + 1, |c| c != '#');
                    if chars.get(quote) == Some(&'"') {
                        raw_string_end(&chars, quote, quote - i - 1)
                    } else {
                        i
                    }
                }
                '\'' => char_end(&chars, i),
                _ => i,
            };
            if end == i {
                if c == '\n' {
                    code.push(String::new());
                } else {
                    code.last_mut().unwrap().push(c);
                }
                i += 1;
            } else {
                let lines = chars[i..end].iter().filter(|c| **c == '\n').count();
                code.extend(std::iter::repeat_n(String::new(), lines));
                i = end;
            }
        }
        Self {
            name,
            code,
            comments,
        }
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn ends_with_byte_prefix(code: &[String]) -> bool {
    let line = code.last().unwrap();
    line.strip_suffix('b')
        .is_some_and(|l| !l.ends_with(is_word))
}

fn find(chars: &[char], from: usize, wanted: impl Fn(char) -> bool) -> usize {
    (from..chars.len())
        .find(|&j| wanted(chars[j]))
        .unwrap_or(chars.len())
}

fn string_end(chars: &[char], start: usize) -> usize {
    let mut i = start + 1;
    while chars[i] != '"' {
        i += if chars[i] == '\\' { 2 } else { 1 };
    }
    i + 1
}

fn raw_string_end(chars: &[char], quote: usize, hashes: usize) -> usize {
    (quote + 1..chars.len())
        .find(|&j| {
            chars[j] == '"' && chars[j + 1..].iter().take_while(|c| **c == '#').count() >= hashes
        })
        .unwrap()
        + 1
        + hashes
}

/// The end of a character literal, or `start` for a lifetime.
fn char_end(chars: &[char], start: usize) -> usize {
    if chars[start + 1] == '\\' {
        find(chars, start + 3, |c| c == '\'') + 1
    } else if chars.get(start + 2) == Some(&'\'') {
        start + 3
    } else {
        start
    }
}

/// The names a line of code declares, with the keyword that does it.
fn declared(line: &str) -> Vec<(&str, &str)> {
    const KEYWORDS: &[&str] = &[
        "fn", "struct", "enum", "trait", "type", "const", "static", "mod",
    ];
    let words: Vec<&str> = line
        .split(|c| !is_word(c))
        .filter(|w| !w.is_empty())
        .collect();
    words
        .windows(2)
        .filter(|w| KEYWORDS.contains(&w[0]) && !["fn", "mut"].contains(&w[1]))
        .map(|w| (w[0], w[1]))
        .collect()
}

/// `set_up_workspace` out of the module `scenario_0003_set_up_workspace`.
fn scenario_slug(module: &str) -> Option<&str> {
    let rest = module.strip_prefix("scenario_")?;
    let (number, slug) = rest.split_once('_')?;
    (number.len() == 4 && number.chars().all(|c| c.is_ascii_digit())).then_some(slug)
}

fn words(name: &str) -> Vec<String> {
    const FREE: &[&str] = &[
        "is_", "has_", "as_", "to_", "into_", "from_", "with_", "on_",
    ];
    if name.contains('_')
        || name.chars().all(char::is_uppercase)
        || !name.contains(char::is_uppercase)
    {
        let name = name.to_lowercase();
        let name = FREE
            .iter()
            .find_map(|p| name.strip_prefix(p))
            .unwrap_or(&name);
        return name
            .split('_')
            .filter(|w| !w.is_empty())
            .map(String::from)
            .collect();
    }
    let mut out: Vec<String> = Vec::new();
    for c in name.chars() {
        if c.is_uppercase() || out.is_empty() {
            out.push(String::new());
        }
        out.last_mut().unwrap().extend(c.to_lowercase());
    }
    out
}

fn assert_none(found: &[String], rule: &str) {
    assert!(
        found.is_empty(),
        "docs/CONVENTIONS.md, {rule}:\n{}",
        found.join("\n")
    );
}

/// The IDs of the documents a comment may point at.
fn document_ids() -> BTreeSet<String> {
    ["docs/adrs", "docs/specs"]
        .iter()
        .flat_map(|dir| std::fs::read_dir(repo().join(dir)).unwrap().flatten())
        .filter_map(|e| document_id(e.file_name().to_str()?))
        .collect()
}

/// `ADR-0007` out of `ADR-0007-some-title.md`.
fn document_id(name: &str) -> Option<String> {
    let (kind, rest) = name.split_once('-')?;
    let number = rest.get(..4)?;
    (kind.chars().all(|c| c.is_ascii_uppercase())
        && number.chars().all(|c| c.is_ascii_digit())
        && rest[4..].starts_with('-'))
    .then(|| format!("{kind}-{number}"))
}

#[test]
fn a_plain_comment_is_one_line_with_a_link() {
    let ids = document_ids();
    let mut found = Vec::new();
    for source in rust_sources() {
        let mut safety = 0;
        let mut previous = 0;
        for (line, text, trailing) in &source.comments {
            let body = text.trim_start_matches('/').trim();
            if body.starts_with("SAFETY:") || safety + 1 == *line {
                safety = *line;
                continue;
            }
            let linked = body.contains("https://")
                || body
                    .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
                    .any(|w| ids.contains(w));
            if !linked || *trailing || previous + 1 == *line {
                found.push(format!("{}:{line}: {text}", source.name));
            }
            previous = *line;
        }
    }
    assert_none(
        &found,
        "rule 7: a comment is one line, on its own line, naming an existing ADR or SPEC or a URL",
    );
}

#[test]
fn every_unsafe_block_says_why_it_is_sound() {
    let mut found = Vec::new();
    for source in rust_sources() {
        for (n, line) in source.code.iter().enumerate() {
            let opens = line.split(|c| !is_word(c)).any(|w| w == "unsafe");
            let explained = source.comments.iter().any(|(at, text, _)| {
                text.contains("SAFETY:") && (n.saturating_sub(4)..=n).contains(at)
            });
            if opens && !explained {
                found.push(format!("{}:{}", source.name, n + 1));
            }
        }
    }
    assert_none(&found, "rule 7.2");
}

#[test]
fn names_are_short_and_from_the_domain() {
    const VAGUE: &[&str] = &[
        "util", "utils", "helper", "helpers", "common", "misc", "data", "info", "manager",
    ];
    /// Defined in `docs/TERMS.md`.
    const TERMS: &[&str] = &["ServerInfo", "server_info", "common_name"];
    let mut found = Vec::new();
    for source in rust_sources() {
        let mut is_test = source.name.starts_with("tests/") || source.name.ends_with("/tests.rs");
        for (n, line) in source.code.iter().enumerate() {
            is_test |= line.contains("#[cfg(test)]");
            for (kind, name) in declared(line) {
                let at = format!("{}:{}: {kind} {name}", source.name, n + 1);
                let words = words(scenario_slug(name).unwrap_or(name));
                let is_vague = words.iter().any(|w| VAGUE.contains(&w.as_str()));
                if name.starts_with("test_") {
                    found.push(format!("{at} (rule 5: no test_ prefix)"));
                }
                if is_test && kind == "fn" {
                    continue;
                }
                if words.len() > 4 {
                    found.push(format!("{at} (rule 2: over four words)"));
                }
                if is_vague && !TERMS.contains(&name) {
                    found.push(format!("{at} (rule 4: vague)"));
                }
                if name.starts_with("get_") && source.name != "src/api/http.rs" {
                    found.push(format!("{at} (rule 3.5: no get_)"));
                }
            }
        }
    }
    assert_none(&found, "naming");
}

#[test]
fn documents_are_numbered_and_in_their_directory() {
    let mut found = Vec::new();
    for (dir, kind) in [
        ("adrs", "ADR"),
        ("specs", "SPEC"),
        ("plans", "PLAN"),
        ("scenarios", "SCENARIO"),
        ("backlog", "BACKLOG"),
    ] {
        let mut seen = BTreeMap::new();
        for entry in std::fs::read_dir(repo().join("docs").join(dir))
            .unwrap()
            .flatten()
        {
            let name = entry.file_name().into_string().unwrap();
            if entry.path().is_dir() || name == "README.md" {
                continue;
            }
            match document_id(&name).filter(|id| id.starts_with(&format!("{kind}-"))) {
                None => found.push(format!("docs/{dir}/{name}: not {kind}-0000-summary.md")),
                Some(id) => {
                    if let Some(other) = seen.insert(id, name.clone()) {
                        found.push(format!("docs/{dir}: {other} and {name} share a number"));
                    }
                }
            }
        }
        assert!(!seen.is_empty(), "docs/{dir} is empty");
    }
    assert_none(&found, "where everything else goes");
}

#[test]
fn every_scenario_has_its_module_and_every_module_its_scenario() {
    /// Runbooks for a live server, run by hand.
    const BY_HAND: &[&str] = &["SCENARIO-0001", "SCENARIO-0002"];
    let main = read("tests/e2e/main.rs");
    let modules: BTreeSet<String> = std::fs::read_dir(repo().join("tests/e2e"))
        .unwrap()
        .flatten()
        .filter_map(|e| Some(e.file_name().to_str()?.strip_suffix(".rs")?.to_string()))
        .filter(|name| name != "main")
        .collect();
    let mut found = Vec::new();
    let mut expected = BTreeSet::new();
    for module in &modules {
        if !main.lines().any(|l| l == format!("mod {module};")) {
            found.push(format!("tests/e2e/main.rs does not declare {module}"));
        }
        if let Some(slug) = scenario_slug(module) {
            let number = &module["scenario_".len()..][..4];
            expected.insert(format!("SCENARIO-{number}-{}.md", slug.replace('_', "-")));
        }
    }
    assert!(!expected.is_empty(), "the scenario modules moved");
    let documents: BTreeSet<String> = std::fs::read_dir(repo().join("docs/scenarios"))
        .unwrap()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|name| document_id(name).is_some_and(|id| !BY_HAND.contains(&id.as_str())))
        .collect();
    for name in expected.symmetric_difference(&documents) {
        found.push(format!("{name}: only one of the document and its module"));
    }
    assert_none(&found, "end-to-end tests");
}

#[test]
fn links_between_documents_lead_somewhere() {
    let mut files = vec![repo().join("README.md"), repo().join("AGENTS.md")];
    walk(&repo().join("docs"), &mut files);
    files.retain(|p| p.extension().is_some_and(|e| e == "md"));
    let mut found = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        for target in text.split("](").skip(1).filter_map(|t| t.split(')').next()) {
            let path = target.split('#').next().unwrap();
            let is_file = path.strip_suffix(".md").is_some() || path.ends_with('/');
            if is_file && !path.contains("://") && !file.parent().unwrap().join(path).exists() {
                found.push(format!("{}: {target}", file.display()));
            }
        }
    }
    assert_none(&found, "a link to a document that is not there");
}

#[test]
fn the_makefile_has_the_required_targets() {
    let makefile = read("Makefile");
    let mut found = Vec::new();
    for name in [
        "setup",
        "build",
        "format",
        "lint",
        "test",
        "test-all",
        "e2e",
        "e2e-all",
        "check",
        "run",
        "install",
        "docs",
        "docs-build",
    ] {
        if !makefile.lines().any(|l| l.starts_with(&format!("{name}:"))) {
            found.push(format!("no target `{name}`"));
        }
    }
    for line in makefile.lines() {
        let Some((name, _)) = line.split_once(':') else {
            continue;
        };
        let is_target = !name.is_empty()
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            && !line.contains(":=");
        if is_target && !makefile.contains(&format!(".PHONY: {name}\n")) {
            found.push(format!("`{name}` is not .PHONY"));
        }
    }
    assert_none(&found, "Makefile");
}

#[test]
fn the_scanner_tells_comments_from_strings() {
    let source = Source::scan(
        "x.rs".into(),
        "let a = \"// no\"; // yes\nlet b = r#\"\n// no\"#;\nlet c = '\"'; /* yes */\n/// doc\nfn f<'a>() {}\n",
    );
    let lines: Vec<_> = source.comments.iter().map(|(n, _, t)| (*n, *t)).collect();
    assert_eq!(lines, [(1, true), (4, false)]);
    assert_eq!(declared(&source.code[5]), [("fn", "f")]);
}
