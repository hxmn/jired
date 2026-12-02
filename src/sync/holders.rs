//! Sets of holders, compared and merged: the arithmetic every administration
//! file that lists who holds what is synced by.
//!
//! A grant in `permission-scheme.toml` and a membership in `admin/roles.toml`
//! are both a pair — a key and a holder — and a file is a set of them. Two
//! sides adding or removing pairs never contradict each other, so neither file
//! has conflicts to record.

use std::collections::{BTreeMap, BTreeSet};

/// Key → the holders it lists.
pub type Sets = BTreeMap<String, BTreeSet<String>>;

/// One (key, holder) pair: a grant, a membership.
pub type Pair = (String, String);

fn pairs(sets: &Sets) -> BTreeSet<Pair> {
    sets.iter()
        .flat_map(|(key, holders)| holders.iter().map(move |h| (key.clone(), h.clone())))
        .collect()
}

/// Pairs `to` has that `from` lacks, and the reverse; both sorted.
pub fn diff(from: &Sets, to: &Sets) -> (Vec<Pair>, Vec<Pair>) {
    let (from, to) = (pairs(from), pairs(to));
    (
        to.difference(&from).cloned().collect(),
        from.difference(&to).cloned().collect(),
    )
}

/// The working sets with what the server did since `base` applied to them.
///
/// `(working − (base − remote)) ∪ (remote − base)`: a pair the server dropped
/// leaves, one it added joins, and the file's own additions and removals
/// stand. A pair both sides added, or both removed, comes out once. The keys
/// are the remote's, plus any that end up holding something.
pub fn merge(base: &Sets, remote: &Sets, working: &Sets) -> Sets {
    let (b, r) = (pairs(base), pairs(remote));
    let dropped: BTreeSet<_> = b.difference(&r).cloned().collect();
    let added: BTreeSet<_> = r.difference(&b).cloned().collect();
    let mut merged: Sets = remote
        .keys()
        .map(|k| (k.clone(), BTreeSet::new()))
        .collect();
    for (key, holder) in pairs(working).difference(&dropped).chain(added.iter()) {
        merged
            .entry(key.clone())
            .or_default()
            .insert(holder.clone());
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sets(pairs: &[(&str, &str)], keys: &[&str]) -> Sets {
        let mut s: Sets = keys
            .iter()
            .map(|k| (k.to_string(), BTreeSet::new()))
            .collect();
        for (k, h) in pairs {
            s.entry(k.to_string()).or_default().insert(h.to_string());
        }
        s
    }

    fn pair(k: &str, h: &str) -> Pair {
        (k.to_string(), h.to_string())
    }

    #[test]
    fn a_diff_is_what_each_side_has_that_the_other_does_not() {
        let from = sets(&[("A", "group:qa"), ("A", "user:jane")], &[]);
        let to = sets(&[("A", "group:qa"), ("B", "user:ilya")], &[]);
        let (added, removed) = diff(&from, &to);
        assert_eq!(added, [pair("B", "user:ilya")]);
        assert_eq!(removed, [pair("A", "user:jane")]);
    }

    #[test]
    fn the_merge_keeps_both_sides_changes() {
        let base = sets(&[("A", "group:qa"), ("A", "user:jane")], &["B"]);
        // The server took jane off and put ilya on B.
        let remote = sets(&[("A", "group:qa"), ("B", "user:ilya")], &[]);
        // The file took qa off and put omar on A.
        let working = sets(&[("A", "user:jane"), ("A", "user:omar")], &["B"]);
        let merged = merge(&base, &remote, &working);
        assert_eq!(merged, sets(&[("A", "user:omar"), ("B", "user:ilya")], &[]));
    }

    #[test]
    fn a_change_both_sides_made_comes_out_once_and_empty_keys_stay() {
        let base = sets(&[("A", "user:jane")], &["C"]);
        let remote = sets(&[("A", "user:ilya")], &["C"]);
        let working = sets(&[("A", "user:ilya")], &["C"]);
        assert_eq!(
            merge(&base, &remote, &working),
            sets(&[("A", "user:ilya")], &["C"])
        );
    }
}
