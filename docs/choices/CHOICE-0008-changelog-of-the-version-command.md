# CHOICE-0008: What `jired version --changelog` prints

**Status:** pending

**Question:** `jired --changelog` has to print the current version's entry. `jired version --changelog` printed the
whole changelog. Does the command's flag change its meaning?

**Options:** keep it, so one flag name has two meanings; change it to match, and add `version --full-changelog`;
remove the flags of the command.

**Chosen:** change it to match, because one name means one thing. `version --changelog --since V` works as before:
the agent instructions older versions wrote tell agents to run it. It is a breaking change, for the next minor
version.

**If you choose otherwise:** in `src/cli/cmd/version.rs`, make `changelog` without `since` return the whole file.
