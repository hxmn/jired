//! Rich-text conversion pipeline [M1.9, M1.10, M2.6].
//!
//! `ADF ⇄ JiredAst ⇄ Markdown` and `wiki ⇄ JiredAst ⇄ Markdown`. One AST means
//! the merge engine, the lossy-region tracking and the file format work the
//! same on both deployments.

pub mod adf;
pub mod ast;
#[expect(clippy::indexing_slicing, clippy::string_slice, reason = "ADR-0088")]
pub mod markdown;
#[expect(clippy::indexing_slicing, clippy::string_slice, reason = "ADR-0088")]
pub mod wiki;

use crate::api::{Markup, RichText};
use ast::{RawBlock, RawStore};

/// Run one issue's conversion, turning a panic in it into an error.
///
/// A reader that panics on one description used to take the whole process
/// with it, and `pull` and `doctor` convert every issue in the workspace: a
/// table header of Cyrillic cells in one issue stopped both for everyone, and
/// an issue new to the workspace with that table could never be pulled at
/// all. Caught here, the caller can fail that one issue and go on.
///
/// The message keeps where it panicked, because that is what makes a report
/// of it fixable. Inside a guarded call the default hook stays quiet, so the
/// panic is said once, in the error the caller reports, and not also as a
/// `thread 'main' panicked` block in the middle of a pull's output; a panic
/// anywhere else is printed exactly as before.
pub fn guarded<T>(f: impl FnOnce() -> T) -> std::result::Result<T, String> {
    use std::cell::{Cell, RefCell};

    thread_local! {
        static GUARDED: Cell<usize> = const { Cell::new(0) };
        static CAUGHT: RefCell<Option<String>> = const { RefCell::new(None) };
    }
    static HOOK: std::sync::Once = std::sync::Once::new();
    HOOK.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if GUARDED.with(Cell::get) == 0 {
                return previous(info);
            }
            let payload = info.payload();
            let message = payload
                .downcast_ref::<&str>()
                .map(std::string::ToString::to_string)
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "a panic with no message".to_string());
            let message = match info.location() {
                Some(at) => format!("{message} (at {}:{})", at.file(), at.line()),
                None => message,
            };
            CAUGHT.with(|c| *c.borrow_mut() = Some(message));
        }));
    });

    GUARDED.with(|g| g.set(g.get() + 1));
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    GUARDED.with(|g| g.set(g.get() - 1));
    outcome.map_err(|_| {
        CAUGHT
            .with(|c| c.borrow_mut().take())
            .unwrap_or_else(|| "a panic with no message".to_string())
    })
}

/// Markdown plus the lossy regions that had to be set aside to produce it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Converted {
    pub markdown: String,
    pub raw: Vec<RawBlock>,
}

impl Converted {
    #[cfg(test)]
    pub fn is_lossy(&self) -> bool {
        !self.raw.is_empty()
    }
}

/// Server rich text → Markdown, capturing anything Markdown cannot express.
pub fn to_markdown(rich: &RichText) -> Converted {
    to_markdown_in(rich, None)
}

/// [`to_markdown`] for a file whose attachments sit in `attachments`, the
/// folder's path relative to the file: an embedded image or an attachment link
/// points into it. See [`markdown::render_with`].
pub fn to_markdown_in(rich: &RichText, attachments: Option<&str>) -> Converted {
    let mut store = RawStore::new();
    let doc = match rich {
        RichText::Adf(v) => adf::to_ast(v, &mut store),
        RichText::Wiki(s) => wiki::to_ast(s, &mut store),
        RichText::Empty => return Converted::default(),
    };
    Converted {
        // The file cannot keep `\r\n`; left in, untouched comments planned as edits (ADR-0040).
        markdown: markdown::render_with(&doc, &store, attachments).replace("\r\n", "\n"),
        raw: store.into_blocks(),
    }
}

/// Markdown → server rich text, reassembling preserved regions from `raw`.
///
/// The regions are rebuilt from their stored originals rather than from the
/// Markdown, which is what guarantees an untouched region pushes back
/// byte-identical.
pub fn from_markdown(md: &str, markup: Markup, raw: &[RawBlock]) -> RichText {
    if md.trim().is_empty() && raw.is_empty() {
        return RichText::Empty;
    }
    let store = RawStore::from_blocks(raw.to_vec());
    let doc = markdown::parse(md, &store);
    match markup {
        Markup::Adf => RichText::Adf(adf::from_ast(&doc, &store)),
        Markup::Wiki => RichText::Wiki(wiki::from_ast(&doc, &store)),
    }
}

/// Regions `md` holds that are not among `raw`: one quoted from another
/// text — a description's panel copied into a new comment — or whose markers
/// were typed by hand. Sent, such a region went out as nothing, text and all,
/// because there is no original to rebuild it from.
pub fn unknown_regions(md: &str, raw: &[RawBlock]) -> Vec<String> {
    let store = RawStore::from_blocks(raw.to_vec());
    let known: std::collections::HashSet<&str> = raw.iter().map(|b| b.id.as_str()).collect();
    markdown::parse(md, &store)
        .raw_ids()
        .into_iter()
        .filter(|id| !known.contains(id.as_str()))
        .collect()
}

/// Regions whose text a user changed since the file was written.
///
/// Compares the current between-marker text against the approximation that was
/// rendered at sync time; a difference means a read-only region was edited.
///
/// Both sides are read back out of their container first: the file writes a
/// region at the indent of whatever encloses it, and the store keeps it without
/// one, so comparing them as they come would call every nested region edited.
///
/// Line endings are compared as `\n` on both sides. A region of a text written
/// on Windows keeps the server's `\r\n` in the store, where nothing else
/// reads it; the file has only ever held `\n` (see [`to_markdown_in`]). Every
/// such region read as edited in a file nobody had touched, and the store
/// `pull` wrote before this was noticed still holds them that way.
pub fn edited_regions(md: &str, raw: &[RawBlock]) -> Vec<String> {
    let lf = |s: &str| s.replace("\r\n", "\n");
    raw.iter()
        .filter(|b| match markdown::region_body(md, &b.id) {
            // A deleted region is an edit too: pushing would drop its content (ADR-0039).
            None => true,
            Some(body) => {
                markdown::dedent_region(lf(&body).trim_end())
                    != markdown::dedent_region(lf(&b.approx_md).trim_end())
            }
        })
        .map(|b| b.id.clone())
        .collect()
}

#[cfg(test)]
mod tests;
