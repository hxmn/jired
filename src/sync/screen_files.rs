//! A project's screens as files under `admin/screens/`.
//!
//! (Not `screen.rs`, which is something else: the check that a field is on an
//! issue's edit screen.)
//!
//! A screen is ordered — tabs in order, fields in order on each — so unlike a
//! permission scheme or a role it cannot be merged as a set. What it can be is
//! planned: from the screen as the server holds it to the screen as the file
//! wants it, the fewest calls, in an order where every call is legal when it
//! is sent. [`plan`] is that, and [`apply`] is the oracle its tests check it
//! against.

use crate::api::model;
use crate::api::screens::FieldPlace;
use crate::doc::screens::ScreenDoc;

/// A tab a call names: one the server has, by id, or one this plan creates,
/// by name, until the server answers with its id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TabRef {
    Id(String),
    New(String),
}

/// One call that changes a screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScreenOp {
    AddTab {
        name: String,
    },
    RenameTab {
        tab: String,
        name: String,
    },
    RemoveField {
        tab: String,
        field: String,
    },
    AddField {
        tab: TabRef,
        field: String,
    },
    MoveField {
        tab: TabRef,
        field: String,
        place: FieldPlace,
    },
    MoveTab {
        tab: TabRef,
        pos: usize,
    },
    DeleteTab {
        tab: String,
    },
}

/// A tab as the plan tracks it: what calls name it by, and its fields.
#[derive(Debug, Clone)]
struct SimTab {
    key: TabRef,
    name: String,
    fields: Vec<String>,
}

fn key_of(tab: &crate::doc::screens::TabDoc) -> TabRef {
    match &tab.id {
        Some(id) => TabRef::Id(id.clone()),
        None => TabRef::New(tab.name.clone()),
    }
}

/// The longest run of `want`'s fields that `cur` already holds in the same
/// order: they stay where they are, and every other field is moved.
fn kept(cur: &[String], want: &[String]) -> Vec<bool> {
    let pos: Vec<Option<usize>> = want
        .iter()
        .map(|f| cur.iter().position(|c| c == f))
        .collect();
    let n = want.len();
    // Longest strictly increasing subsequence of the positions, O(n²): a tab
    // holds tens of fields, not thousands.
    let mut len = vec![0usize; n];
    let mut prev = vec![None; n];
    for i in 0..n {
        let Some(pi) = pos[i] else { continue };
        len[i] = 1;
        for j in 0..i {
            if let Some(pj) = pos[j] {
                if pj < pi && len[j] + 1 > len[i] {
                    len[i] = len[j] + 1;
                    prev[i] = Some(j);
                }
            }
        }
    }
    let mut keep = vec![false; n];
    // On a tie, the first longest run found.
    let mut at = (0..n)
        .filter(|&i| len[i] > 0)
        .max_by(|&a, &b| len[a].cmp(&len[b]).then(b.cmp(&a)));
    while let Some(i) = at {
        keep[i] = true;
        at = prev[i];
    }
    keep
}

/// The calls that turn `current` into `wanted`, in an order every one of them
/// is legal in: new tabs, renames, fields leaving a tab, fields arriving,
/// order within each tab, tab order, and tabs deleted last — so that a field
/// moved off a tab has left it before the tab goes.
pub fn plan(current: &model::Screen, wanted: &ScreenDoc) -> Vec<ScreenOp> {
    let mut ops = Vec::new();
    let mut sim: Vec<SimTab> = current
        .tabs
        .iter()
        .map(|t| SimTab {
            key: TabRef::Id(t.id.clone()),
            name: t.name.clone(),
            fields: t.fields.iter().map(|f| f.id.clone()).collect(),
        })
        .collect();
    let kept_ids: Vec<&str> = wanted.tabs.iter().filter_map(|t| t.id.as_deref()).collect();
    let deleted: Vec<String> = current
        .tabs
        .iter()
        .filter(|t| !kept_ids.contains(&t.id.as_str()))
        .map(|t| t.id.clone())
        .collect();

    // 1. New tabs, in the file's order: each lands last.
    for t in wanted.tabs.iter().filter(|t| t.id.is_none()) {
        ops.push(ScreenOp::AddTab {
            name: t.name.clone(),
        });
        sim.push(SimTab {
            key: key_of(t),
            name: t.name.clone(),
            fields: Vec::new(),
        });
    }
    // 2. Renames.
    for t in &wanted.tabs {
        let Some(id) = &t.id else { continue };
        if let Some(s) = sim.iter_mut().find(|s| s.key == TabRef::Id(id.clone())) {
            if s.name != t.name {
                ops.push(ScreenOp::RenameTab {
                    tab: id.clone(),
                    name: t.name.clone(),
                });
                s.name = t.name.clone();
            }
        }
    }
    // Where the file puts each field.
    let home = |field: &str| {
        wanted
            .tabs
            .iter()
            .find(|t| t.fields.iter().any(|f| f == field))
            .map(key_of)
    };
    // 3. Fields leaving a tab — for another, or for nowhere. One on a tab that
    // is about to be deleted and is wanted nowhere goes with the tab, uncalled.
    for s in sim.iter_mut() {
        let TabRef::Id(id) = s.key.clone() else {
            continue;
        };
        let going = deleted.contains(&id);
        let mut stay = Vec::new();
        for f in std::mem::take(&mut s.fields) {
            match home(&f) {
                Some(k) if k == s.key => stay.push(f),
                None if going => stay.push(f),
                _ => ops.push(ScreenOp::RemoveField {
                    tab: id.clone(),
                    field: f,
                }),
            }
        }
        s.fields = stay;
    }
    // 4. Fields arriving: each lands last on its tab.
    for t in &wanted.tabs {
        let key = key_of(t);
        let Some(s) = sim.iter_mut().find(|s| s.key == key) else {
            continue;
        };
        for f in &t.fields {
            if !s.fields.contains(f) {
                ops.push(ScreenOp::AddField {
                    tab: key.clone(),
                    field: f.clone(),
                });
                s.fields.push(f.clone());
            }
        }
    }
    // 5. Order within each tab: the longest run already in order stays, and
    // every other field is moved, in the file's order, after the one before it
    // — which is by then where it belongs.
    for t in &wanted.tabs {
        let key = key_of(t);
        let Some(s) = sim.iter_mut().find(|s| s.key == key) else {
            continue;
        };
        let keep = kept(&s.fields, &t.fields);
        for (i, f) in t.fields.iter().enumerate() {
            if keep[i] {
                continue;
            }
            let place = match i {
                0 => FieldPlace::First,
                _ => FieldPlace::After(t.fields[i - 1].clone()),
            };
            s.fields.retain(|x| x != f);
            let at = match &place {
                FieldPlace::First => 0,
                FieldPlace::After(o) => s.fields.iter().position(|x| x == o).map_or(0, |p| p + 1),
            };
            s.fields.insert(at, f.clone());
            ops.push(ScreenOp::MoveField {
                tab: key.clone(),
                field: f.clone(),
                place,
            });
        }
    }
    // 6. Tab order: the file's, with the tabs about to go after it.
    let order: Vec<TabRef> = wanted
        .tabs
        .iter()
        .map(key_of)
        .chain(deleted.iter().map(|id| TabRef::Id(id.clone())))
        .collect();
    for (i, want) in order.iter().enumerate() {
        if sim.get(i).map(|s| &s.key) == Some(want) {
            continue;
        }
        if let Some(from) = sim.iter().position(|s| &s.key == want) {
            let tab = sim.remove(from);
            sim.insert(i, tab);
            ops.push(ScreenOp::MoveTab {
                tab: want.clone(),
                pos: i,
            });
        }
    }
    // 7. Tabs deleted, last.
    for id in deleted {
        ops.push(ScreenOp::DeleteTab { tab: id });
    }
    ops
}

/// What a server holding `current` would hold after `ops`: a tab the plan
/// created is given the id `new:<name>`.
pub fn apply(current: &model::Screen, ops: &[ScreenOp]) -> model::Screen {
    let mut screen = current.clone();
    let id_of = |r: &TabRef| match r {
        TabRef::Id(id) => id.clone(),
        TabRef::New(name) => format!("new:{name}"),
    };
    let tab = |s: &mut model::Screen, id: &str| -> usize {
        s.tabs
            .iter()
            .position(|t| t.id == id)
            .unwrap_or_else(|| panic!("no tab {id}"))
    };
    for op in ops {
        match op {
            ScreenOp::AddTab { name } => screen.tabs.push(model::ScreenTab {
                id: format!("new:{name}"),
                name: name.clone(),
                fields: Vec::new(),
            }),
            ScreenOp::RenameTab { tab: t, name } => {
                let i = tab(&mut screen, t);
                screen.tabs[i].name = name.clone();
            }
            ScreenOp::RemoveField { tab: t, field } => {
                let i = tab(&mut screen, t);
                let before = screen.tabs[i].fields.len();
                screen.tabs[i].fields.retain(|f| &f.id != field);
                assert_eq!(
                    before,
                    screen.tabs[i].fields.len() + 1,
                    "{field} not on {t}"
                );
            }
            ScreenOp::AddField { tab: t, field } => {
                assert!(
                    !screen
                        .tabs
                        .iter()
                        .any(|x| x.fields.iter().any(|f| &f.id == field)),
                    "{field} is already on the screen"
                );
                let i = tab(&mut screen, &id_of(t));
                screen.tabs[i].fields.push(model::ScreenField {
                    id: field.clone(),
                    name: None,
                });
            }
            ScreenOp::MoveField {
                tab: t,
                field,
                place,
            } => {
                let i = tab(&mut screen, &id_of(t));
                let fields = &mut screen.tabs[i].fields;
                let from = fields
                    .iter()
                    .position(|f| &f.id == field)
                    .expect("on the tab");
                let f = fields.remove(from);
                let at = match place {
                    FieldPlace::First => 0,
                    FieldPlace::After(o) => {
                        fields
                            .iter()
                            .position(|x| &x.id == o)
                            .expect("anchor on the tab")
                            + 1
                    }
                };
                fields.insert(at, f);
            }
            ScreenOp::MoveTab { tab: t, pos } => {
                let i = tab(&mut screen, &id_of(t));
                let moved = screen.tabs.remove(i);
                screen.tabs.insert(*pos, moved);
            }
            ScreenOp::DeleteTab { tab: t } => {
                let i = tab(&mut screen, t);
                screen.tabs.remove(i);
            }
        }
    }
    screen
}

/// Whether a screen is what a file asks for: the same name, the same tabs in
/// the same order — by id where the file gives one — and the same fields in
/// the same order on each. Comments, spacing and field names do not count.
pub fn same(a: &model::Screen, b: &ScreenDoc) -> bool {
    a.name == b.name
        && a.tabs.len() == b.tabs.len()
        && a.tabs.iter().zip(&b.tabs).all(|(x, y)| {
            x.name == y.name
                && y.id.as_ref().is_none_or(|id| *id == x.id)
                && x.fields.len() == y.fields.len()
                && x.fields.iter().zip(&y.fields).all(|(f, g)| f.id == *g)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::screens::TabDoc;

    fn screen(tabs: &[(&str, &str, &[&str])]) -> model::Screen {
        model::Screen {
            id: "1".into(),
            name: "S".into(),
            tabs: tabs
                .iter()
                .map(|(id, name, fields)| model::ScreenTab {
                    id: id.to_string(),
                    name: name.to_string(),
                    fields: fields
                        .iter()
                        .map(|f| model::ScreenField {
                            id: f.to_string(),
                            name: None,
                        })
                        .collect(),
                })
                .collect(),
        }
    }

    fn doc(tabs: &[(Option<&str>, &str, &[&str])]) -> ScreenDoc {
        ScreenDoc {
            id: "1".into(),
            name: "S".into(),
            tabs: tabs
                .iter()
                .map(|(id, name, fields)| TabDoc {
                    id: id.map(str::to_string),
                    name: name.to_string(),
                    fields: fields.iter().map(|f| f.to_string()).collect(),
                })
                .collect(),
        }
    }

    fn moves(ops: &[ScreenOp]) -> usize {
        ops.iter()
            .filter(|o| matches!(o, ScreenOp::MoveField { .. }))
            .count()
    }

    fn checked(cur: &model::Screen, want: &ScreenDoc) -> Vec<ScreenOp> {
        let ops = plan(cur, want);
        assert!(same(&apply(cur, &ops), want), "{ops:?}");
        ops
    }

    #[test]
    fn nothing_to_do_is_no_calls() {
        let cur = screen(&[("10", "Main", &["a", "b", "c"])]);
        assert!(plan(&cur, &doc(&[(Some("10"), "Main", &["a", "b", "c"])])).is_empty());
    }

    #[test]
    fn a_field_inserted_in_the_middle_is_one_add_and_one_move() {
        let cur = screen(&[("10", "Main", &["a", "b", "c"])]);
        let ops = checked(&cur, &doc(&[(Some("10"), "Main", &["a", "x", "b", "c"])]));
        assert_eq!(
            ops,
            [
                ScreenOp::AddField {
                    tab: TabRef::Id("10".into()),
                    field: "x".into()
                },
                ScreenOp::MoveField {
                    tab: TabRef::Id("10".into()),
                    field: "x".into(),
                    place: FieldPlace::After("a".into())
                },
            ]
        );
    }

    #[test]
    fn a_field_moved_down_five_places_is_one_move() {
        let cur = screen(&[("10", "Main", &["a", "b", "c", "d", "e", "f"])]);
        let ops = checked(
            &cur,
            &doc(&[(Some("10"), "Main", &["b", "c", "d", "e", "f", "a"])]),
        );
        assert_eq!(ops.len(), 1, "{ops:?}");
        assert_eq!(moves(&ops), 1);
    }

    #[test]
    fn two_fields_swapped_is_one_move_and_a_reversed_four_is_three() {
        let cur = screen(&[("10", "Main", &["a", "b"])]);
        assert_eq!(
            moves(&checked(&cur, &doc(&[(Some("10"), "Main", &["b", "a"])]))),
            1
        );
        let cur = screen(&[("10", "Main", &["a", "b", "c", "d"])]);
        let ops = checked(&cur, &doc(&[(Some("10"), "Main", &["d", "c", "b", "a"])]));
        assert_eq!(moves(&ops), 3, "{ops:?}");
    }

    #[test]
    fn a_field_moved_to_another_tab_is_a_remove_an_add_and_a_move_unless_last() {
        let cur = screen(&[("10", "Main", &["a", "b"]), ("11", "More", &["c"])]);
        let last = checked(
            &cur,
            &doc(&[
                (Some("10"), "Main", &["a"]),
                (Some("11"), "More", &["c", "b"]),
            ]),
        );
        assert_eq!(
            last,
            [
                ScreenOp::RemoveField {
                    tab: "10".into(),
                    field: "b".into()
                },
                ScreenOp::AddField {
                    tab: TabRef::Id("11".into()),
                    field: "b".into()
                },
            ]
        );
        let first = checked(
            &cur,
            &doc(&[
                (Some("10"), "Main", &["a"]),
                (Some("11"), "More", &["b", "c"]),
            ]),
        );
        assert_eq!(first.len(), 3, "{first:?}");
        assert_eq!(moves(&first), 1);
    }

    #[test]
    fn a_new_tab_is_made_and_filled() {
        let cur = screen(&[("10", "Main", &["a", "b"])]);
        let ops = checked(
            &cur,
            &doc(&[(Some("10"), "Main", &["a"]), (None, "Review", &["b", "x"])]),
        );
        assert_eq!(
            ops[0],
            ScreenOp::AddTab {
                name: "Review".into()
            }
        );
        assert!(ops.contains(&ScreenOp::AddField {
            tab: TabRef::New("Review".into()),
            field: "x".into()
        }));
    }

    #[test]
    fn a_tab_is_deleted_after_its_field_moved_off_and_tabs_are_renamed_and_reordered() {
        let cur = screen(&[
            ("10", "Main", &["a"]),
            ("11", "Old", &["b", "c"]),
            ("12", "Last", &[]),
        ]);
        let want = doc(&[
            (Some("12"), "First", &[]),
            (Some("10"), "Main", &["a", "b"]),
        ]);
        let ops = checked(&cur, &want);
        assert_eq!(ops.last(), Some(&ScreenOp::DeleteTab { tab: "11".into() }));
        assert!(ops.contains(&ScreenOp::RenameTab {
            tab: "12".into(),
            name: "First".into()
        }));
        // `c` goes with its tab: no call is spent taking it off first.
        assert!(!ops
            .iter()
            .any(|o| matches!(o, ScreenOp::RemoveField { field, .. } if field == "c")));
    }

    /// A small deterministic generator: no new dependency for a property test.
    struct XorShift(u64);
    impl XorShift {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn below(&mut self, n: usize) -> usize {
            (self.next() % n as u64) as usize
        }
    }

    fn lcs(a: &[String], b: &[String]) -> usize {
        let mut t = vec![vec![0usize; b.len() + 1]; a.len() + 1];
        for i in 1..=a.len() {
            for j in 1..=b.len() {
                t[i][j] = if a[i - 1] == b[j - 1] {
                    t[i - 1][j - 1] + 1
                } else {
                    t[i - 1][j].max(t[i][j - 1])
                };
            }
        }
        t[a.len()][b.len()]
    }

    #[test]
    fn any_screen_is_turned_into_any_other_with_the_fewest_moves() {
        let mut rng = XorShift(0x5eed_1234_abcd_0001);
        let pool: Vec<String> = (0..12).map(|i| format!("f{i}")).collect();
        for _ in 0..400 {
            // A current screen: a few tabs, a random subset of the pool spread over them.
            let ntabs = 1 + rng.below(4);
            let mut cur_tabs: Vec<(String, String, Vec<String>)> = (0..ntabs)
                .map(|i| (format!("{}", 10 + i), format!("T{i}"), Vec::new()))
                .collect();
            for f in &pool {
                if rng.below(3) > 0 {
                    let t = rng.below(ntabs);
                    cur_tabs[t].2.push(f.clone());
                }
            }
            // A wanted screen: some tabs kept (renamed, reordered), some new,
            // fields reshuffled over them.
            let mut want: Vec<(Option<String>, String, Vec<String>)> = Vec::new();
            for (id, name, _) in &cur_tabs {
                if rng.below(4) > 0 {
                    let name = if rng.below(4) == 0 {
                        format!("{name}*")
                    } else {
                        name.clone()
                    };
                    want.push((Some(id.clone()), name, Vec::new()));
                }
            }
            for i in 0..rng.below(3) {
                want.push((None, format!("N{i}"), Vec::new()));
            }
            if want.is_empty() {
                want.push((None, "N".into(), Vec::new()));
            }
            for i in (1..want.len()).rev() {
                let j = rng.below(i + 1);
                want.swap(i, j);
            }
            for f in &pool {
                if rng.below(3) > 0 {
                    let t = rng.below(want.len());
                    let at = rng.below(want[t].2.len() + 1);
                    want[t].2.insert(at, f.clone());
                }
            }
            let cur = model::Screen {
                id: "1".into(),
                name: "S".into(),
                tabs: cur_tabs
                    .iter()
                    .map(|(id, name, fs)| model::ScreenTab {
                        id: id.clone(),
                        name: name.clone(),
                        fields: fs
                            .iter()
                            .map(|f| model::ScreenField {
                                id: f.clone(),
                                name: None,
                            })
                            .collect(),
                    })
                    .collect(),
            };
            let wanted = ScreenDoc {
                id: "1".into(),
                name: "S".into(),
                tabs: want
                    .iter()
                    .map(|(id, name, fs)| TabDoc {
                        id: id.clone(),
                        name: name.clone(),
                        fields: fs.clone(),
                    })
                    .collect(),
            };
            let ops = plan(&cur, &wanted);
            let after = apply(&cur, &ops);
            assert!(same(&after, &wanted), "{cur:?}\n{wanted:?}\n{ops:?}");
            // Per tab: never more moves than the fields out of the longest run
            // already in order.
            for t in &wanted.tabs {
                let key = key_of(t);
                let n = ops
                    .iter()
                    .filter(|o| matches!(o, ScreenOp::MoveField { tab, .. } if *tab == key))
                    .count();
                let before: Vec<String> = match &t.id {
                    Some(id) => cur
                        .tabs
                        .iter()
                        .find(|x| &x.id == id)
                        .map(|x| {
                            x.fields
                                .iter()
                                .map(|f| f.id.clone())
                                .filter(|f| t.fields.contains(f))
                                .collect()
                        })
                        .unwrap_or_default(),
                    None => Vec::new(),
                };
                let bound = t.fields.len() - lcs(&before, &t.fields);
                assert!(n <= bound, "{n} moves > {bound} in {t:?}: {ops:?}");
            }
        }
    }
}
