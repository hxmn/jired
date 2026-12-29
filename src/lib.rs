//! jired — offline-first Jira issues as Markdown files.
//!
//! The library is the inside of the two binaries, not an API for other crates:
//! it exports what they start with, and everything else is private (ADR-0083).
//!
//! Module map (see `docs/architecture.md`):
//!
//! | module | role |
//! |---|---|
//! | `error` | error taxonomy and the stable exit-code table |
//! | `json` | versioned machine-readable output contract |
//! | `config` | flag → env → local → global → prompt resolution |
//! | `workspace` | `.jired/` layout, run lock, `.gitignore` |
//! | `store` | SQLite session and state databases |
//! | `auth` | credential storage (keychain or encrypted blob) |
//! | `api` | Jira REST abstraction over Cloud and Data Center |
//! | `convert` | rich text: ADF/wiki ⇄ `JiredAst` ⇄ Markdown |
//! | `doc` | issue file format: frontmatter and sections |
//! | `style` | terminal colour, decided once per stream |
//! | `sync` | fetch/pull/push engine and three-way merge |
//! | `project` | filesystem projector: names, files, links |
//! | `rules` | sprint, release and filter rules, apart from their commands |
//! | `report` | figures read back off the working copy |
//! | `tui` | full-screen interactive screens |

mod api;
mod auth;
mod cli;
mod config;
mod context;
mod convert;
mod doc;
mod error;
mod json;
mod project;
#[cfg(feature = "fixtures")]
mod record;
mod report;
mod rules;
mod store;
mod style;
mod sync;
mod tui;
mod value;
mod workspace;

pub use cli::main;
#[cfg(feature = "fixtures")]
pub use record::main as record;
