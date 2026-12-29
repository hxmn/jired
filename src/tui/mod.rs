//! Full-screen interactive screens [M4.6].
//!
//! Two rules shape everything here. The alternate screen is entered on
//! **stderr**, never stdout, so a screen can run in front of `--json` without
//! corrupting the result document. And every screen is a plain state machine —
//! [`Screen::handle`] takes a key and [`Screen::render`] draws a frame — so the
//! interesting behaviour is testable against a `TestBackend` without a terminal
//! anywhere in the loop.
//!
//! The line-based prompts in [`crate::cli::cmd::prompt`] remain the fallback:
//! this layer is only reachable when [`available`] says the terminal can do it,
//! and callers degrade to prompts and then to exit 7 when it cannot.

pub mod catalog;
mod controller;
pub mod create;
pub mod edit;
mod field;
mod form;
mod input;
pub mod logwork;
pub mod pick;
mod picker;
pub mod report;
pub mod sprint;
mod theme;
pub mod watch;
pub mod when;

use crate::error::{JiredError, Result};
use crossterm::event::{self, Event, KeyEvent, KeyEventKind};
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use crossterm::ExecutableCommand;
use ratatui::backend::CrosstermBackend;
use ratatui::{Frame, Terminal};
use std::io::Stderr;
use std::sync::atomic::{AtomicBool, Ordering};

/// `count` rows or columns, as the terminal measures them.
fn cells(count: usize) -> u16 {
    u16::try_from(count).unwrap_or(u16::MAX)
}

/// Where a list of `len` rows puts its cursor after a move by `delta`. A single
/// step wraps round the ends; a longer one, such as a page, stops at them.
fn moved(selected: usize, delta: isize, len: usize) -> usize {
    let last = len.saturating_sub(1);
    match delta {
        1 if selected >= last => 0,
        -1 if selected == 0 => last,
        _ => selected.saturating_add_signed(delta).min(last),
    }
}

/// What a key press did to a screen.
pub enum Flow<T> {
    /// Keep running.
    Continue,
    /// The user finished; this is the result.
    Done(T),
    /// The user backed out; nothing was produced.
    Cancel,
}

/// One interactive screen.
pub trait Screen {
    /// What a completed run of this screen produces.
    type Output;

    fn render(&mut self, frame: &mut Frame);
    fn handle(&mut self, key: KeyEvent) -> Flow<Self::Output>;

    /// Text pasted into the screen, typed into whatever has focus. A newline
    /// is a space: pasted unbracketed, the first one was an Enter that ended
    /// the form with half a summary, and `sprint add` sent that to Jira, while
    /// the rest of the paste went on to the shell. A screen with a field of
    /// several lines can take them as they are.
    fn paste(&mut self, text: &str) -> Flow<Self::Output> {
        for c in text.chars() {
            let c = if matches!(c, '\n' | '\r') { ' ' } else { c };
            let key = KeyEvent::new(
                crossterm::event::KeyCode::Char(c),
                crossterm::event::KeyModifiers::NONE,
            );
            match self.handle(key) {
                Flow::Continue => {}
                other => return other,
            }
        }
        Flow::Continue
    }
}

/// Whether a full-screen interface stands a chance of working.
///
/// The screens draw on stderr and read from stdin, so both have to be a
/// terminal; `TERM=dumb` and `NO_COLOR`-style opt-outs are honoured because a
/// caller that cannot render escape sequences is better served by prompts.
pub fn available() -> bool {
    use std::io::IsTerminal;
    if is_opted_out(std::env::var_os("JIRED_NO_TUI").as_deref()) {
        return false;
    }
    std::io::stdin().is_terminal()
        && std::io::stderr().is_terminal()
        && std::env::var("TERM").as_deref() != Ok("dumb")
}

/// Whether the value of `JIRED_NO_TUI` asks for prompts instead of screens.
fn is_opted_out(no_tui: Option<&std::ffi::OsStr>) -> bool {
    no_tui.is_some_and(|v| !v.is_empty())
}

/// Run a screen to completion, returning `None` when the user cancelled.
///
/// The terminal is restored on every exit path — normal return, error, or
/// panic — because a raw-mode terminal left behind is worse than whatever went
/// wrong.
pub fn run<S: Screen>(screen: &mut S) -> Result<Option<S::Output>> {
    let mut terminal = enter()?;
    let outcome = event_loop(&mut terminal, screen);
    leave();
    outcome
}

fn event_loop<S: Screen>(
    terminal: &mut Terminal<CrosstermBackend<Stderr>>,
    screen: &mut S,
) -> Result<Option<S::Output>> {
    loop {
        terminal.draw(|frame| screen.render(frame))?;
        match event::read()? {
            // Windows reports press and release; acting on both types twice (SPEC-0018).
            Event::Key(key) if key.kind == KeyEventKind::Press => match screen.handle(key) {
                Flow::Continue => {}
                Flow::Done(value) => return Ok(Some(value)),
                Flow::Cancel => return Ok(None),
            },
            Event::Paste(text) => match screen.paste(&text) {
                Flow::Continue => {}
                Flow::Done(value) => return Ok(Some(value)),
                Flow::Cancel => return Ok(None),
            },
            Event::Resize(_, _) => terminal.clear()?,
            _ => {}
        }
    }
}

/// True while the alternate screen is up, so the panic hook and `leave` do not
/// emit escape sequences into a terminal that is already back to normal.
static ACTIVE: AtomicBool = AtomicBool::new(false);

fn enter() -> Result<Terminal<CrosstermBackend<Stderr>>> {
    install_panic_hook();
    enable_raw_mode().map_err(|e| {
        JiredError::generic(format!("cannot switch the terminal to raw mode: {e}"))
            .with_hint("run with --no-input to skip the interactive screen")
    })?;
    let mut stderr = std::io::stderr();
    if let Err(e) = stderr.execute(EnterAlternateScreen) {
        let _ = disable_raw_mode();
        return Err(JiredError::generic(format!(
            "cannot open the alternate screen: {e}"
        )));
    }
    // Bracketed, so a newline in a paste is not an Enter key (SPEC-0018).
    let _ = stderr.execute(crossterm::event::EnableBracketedPaste);
    ACTIVE.store(true, Ordering::SeqCst);
    let terminal = Terminal::new(CrosstermBackend::new(stderr));
    if terminal.is_err() {
        leave();
    }
    Ok(terminal?)
}

fn leave() {
    if !ACTIVE.swap(false, Ordering::SeqCst) {
        return;
    }
    let _ = std::io::stderr().execute(crossterm::event::DisableBracketedPaste);
    let _ = std::io::stderr().execute(LeaveAlternateScreen);
    let _ = disable_raw_mode();
}

/// Chain a terminal restore in front of whatever hook is installed, once per
/// process. Without it a panic inside a screen leaves the user with an
/// invisible cursor, no echo, and the panic message painted over the app.
fn install_panic_hook() {
    static INSTALLED: std::sync::Once = std::sync::Once::new();
    INSTALLED.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            leave();
            previous(info);
        }));
    });
}

/// Render a screen once at a fixed size and return the text of each row.
///
/// Every screen test goes through this: rendering independent of the terminal
/// is the whole point of the [`Screen`] split.
#[cfg(test)]
pub(crate) fn render_lines<S: Screen>(screen: &mut S, width: u16, height: u16) -> Vec<String> {
    use ratatui::backend::TestBackend;
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("test terminal");
    terminal.draw(|frame| screen.render(frame)).expect("draw");
    let buffer = terminal.backend().buffer().clone();
    (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screens_can_be_switched_off_from_the_environment() {
        assert!(is_opted_out(Some("1".as_ref())));
        assert!(
            !is_opted_out(Some("".as_ref())),
            "set to nothing is not set"
        );
        assert!(!is_opted_out(None));
    }
}
