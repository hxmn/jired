# ADR-0054: An ambiguous name is refused, never guessed

**Status:** accepted

## Context

People name sprints, users and projects loosely. A bare `17` can be a sprint's id or the `17` in `TSK Sprint 17`. On one instance the ids ran two ahead of the names. The id won silently, and issues went into `TSK Спринт 15`.

## Decision

A name is resolved before anything is written. When its readings disagree, the command stops and lists them. What is stored is the resolved name, in the form push reads.

## Consequences

- `sprint::resolve_sprint` takes a bare number only when every reading gives the same sprint. `id:17` means the id and nothing else.
- `sprint::resolve_sprint` prefers an active sprint, then a future one, over a closed one of the same name. Names repeat across the years.
- `sprint::live_sprint` passes an unknown bare number to the server as an id. The cache may never have been fetched, and refusing would be a dead end. An ambiguous number is still refused.
- `list::run_sprints` sends a numeric `--board` straight through: it may name a board outside the project. It asks for `--board` only when the project's boards give different sprints.
- `sprint::compose` needs a board only when there is a choice. A project with no boards to check against takes the id it was given.
- `create::run` writes the resolved sprint name. Written as typed, `--sprint 17` named no sprint, the push moved the issue nowhere, and it landed in the backlog.
- `set::run` turns a story-point field id into `story_points`, the only place the file keeps it. A `custom:` copy would never be sent.
- `assign::resolve_assignee` searches the users who can be assigned the issue, not everyone, so it does not offer a name the server will refuse. With several issues the first one scopes the search, and the server refuses the others at push time.
- `assign::resolve_assignee` lists several matches and stops. Picking one could assign the wrong person, and nobody reviews that.
- `resolve::run` without `--ours`, `--theirs` or `--done` lists the conflicts and stops.
- `filter::delete` refuses a filter that belongs to someone else. A board or dashboard often depends on it, and the name may have been meant for one's own filter.
- `holding::require` refuses `--project` with `--all-workspaces`, which would point every workspace at one project. `holding::run_each` only warns about `JIRED_PROJECT`, because the variable has other uses.
