# ADR-0068: Lists keep the likeliest row first and explain what they hide

**Status:** accepted

## Context

The pickers, the issue table and the time grid show more rows and columns than fit. A narrowed or cut list looks
like a short one.

## Decision

Lists order rows by likely use, keep the order stable, and say when something is filtered or not drawn. Plain
keys belong to the filter.

## Consequences

- `tui::catalog` puts recently touched issues first, and orders sprints as running, queued, then finished, newest first. When two
  sprints share a name it keeps the higher ranked. It skips `NEW-` issues: with no server key they cannot be parents.
- `tui::edit` lists every sprint in the board cache, closed ones included, and adds the issue's own sprints that the cache
  has never seen, such as another board's. Dropping them would hide where the issue has been.
- `tui::edit` adds a picked label to those already there. Picking two labels gives two.
- `tui::picker` returns an unmatched filter as typed, because a parent key may not be in the workspace. The caller
  decides whether the key exists.
- `tui::picker` ticks with Space, or with Tab when a filter is typed and Space belongs to it. Ticked values keep their
  tick order, which for sprints is the order they happened.
- `tui::picker::best_match` keeps the first of equal scores, the one the caller ranked highest. `max_by_key` would keep the last.
  Adjacent letters, word starts and shorter values score better.
- `tui::form::render_picker` measures the label column over every match. Measuring visible rows would shift it while scrolling.
- `tui::picker` and `tui::report` wrap on single steps and stop at the ends on page jumps.
- `tui::pick` uses only control chords for its own keys, because plain keys go to the filter. Changing the sort column resets the
  direction: carrying over the last one could put trivia on top when looking for urgent work.
- `tui::pick` sorts statuses in workflow order and priorities by urgency, puts blanks last either way, and breaks ties by key.
- `tui::pick` offers only status categories that an issue carries. Older snapshots and local issues have none, and an
  unreadable scope is ignored so that a typo does not empty the list. The hint says first when a list is narrowed.
- `tui::pick` makes age columns wide enough for the heading with its sort arrow. The summary shrinks before the key is pushed
  off the edge. Headings are padded directly, because `fit` would write a dash over a blank one.
- `tui::report` is only as wide as its grid, so totals stay near the names; its width allows for the borders, the marker and a space.
  When the window does not fit, it draws the latest days, says how many are hidden, and keeps them in the totals.
- `tui::report` keeps the totals row in view, and draws help over the whole terminal. A short report's card cut the help
  off at the fifth key.
- `tui::watch` says what Enter will send and marks changed boxes, because ticks are a plan and not a record of keys pressed.
