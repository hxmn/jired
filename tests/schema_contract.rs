//! The machine-readable contract [M5.1].
//!
//! Agents parse jired's stdout, so a document with no published schema — or one
//! that quietly stops matching its schema — is a broken promise they cannot
//! detect. These checks and SCENARIO-0037 make both failures loud:
//!
//! * every `out.emit(...)` in the source has a schema in `schemas/`;
//! * every schema is a valid JSON Schema whose `$id` matches its filename;
//! * the documents commands actually produce validate against them (SCENARIO-0037).

use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn published() -> BTreeSet<String> {
    std::fs::read_dir(repo().join("schemas"))
        .unwrap()
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            (p.extension()? == "json").then(|| p.file_stem()?.to_str().map(str::to_string))?
        })
        .collect()
}

/// Names passed to `Out::emit` anywhere in the source.
///
/// Scanning the source rather than keeping a list is the point: a new command
/// that forgets its schema has to fail here, and a hand-maintained list would
/// simply be forgotten alongside it.
fn emitted() -> BTreeSet<String> {
    fn walk(dir: &Path, out: &mut BTreeSet<String>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                collect(&text, out);
            }
        }
    }

    /// `emit("name"` and `emit(\n    "name"` both count.
    fn collect(text: &str, out: &mut BTreeSet<String>) {
        let mut rest = text;
        while let Some(idx) = rest.find(".emit(") {
            rest = &rest[idx + ".emit(".len()..];
            let head: String = rest.chars().take(80).collect();
            if let Some(start) = head.find('"') {
                let after = &head[start + 1..];
                if let Some(end) = after.find('"') {
                    let name = &after[..end];
                    if head[..start].trim().is_empty()
                        && !name.is_empty()
                        && name.chars().all(|c| c.is_ascii_lowercase() || c == '-')
                    {
                        out.insert(name.to_string());
                    }
                }
            }
        }
    }

    let mut out = BTreeSet::new();
    walk(&repo().join("src"), &mut out);
    out
}

#[test]
fn every_emitted_document_has_a_published_schema() {
    let published = published();
    let missing: Vec<String> = emitted()
        .into_iter()
        .filter(|n| !published.contains(n))
        .collect();
    assert!(
        missing.is_empty(),
        "these documents are emitted with no schema in schemas/: {missing:?}\n\
         add one, or agents have no way to validate the output"
    );
}

#[test]
fn every_published_schema_is_reachable_from_the_cli() {
    let described_elsewhere = ["error", "frontmatter"];
    let emitted = emitted();
    let unused: Vec<String> = published()
        .into_iter()
        .filter(|n| !emitted.contains(n) && !described_elsewhere.contains(&n.as_str()))
        .collect();
    assert!(
        unused.is_empty(),
        "these schemas describe nothing jired emits: {unused:?}"
    );
}

#[test]
fn schema_ids_match_their_filenames() {
    for name in published() {
        let text = std::fs::read_to_string(repo().join(format!("schemas/{name}.json"))).unwrap();
        let doc: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            doc["$id"],
            format!("jired/{name}/1"),
            "{name}.json has a mismatched $id"
        );
        jsonschema::validator_for(&doc)
            .unwrap_or_else(|e| panic!("{name}.json is not a valid JSON Schema: {e}"));
    }
}
