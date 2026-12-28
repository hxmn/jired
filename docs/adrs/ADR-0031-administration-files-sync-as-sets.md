# ADR-0031: Administration files sync as sets

**Status:** accepted

## Decision

`permission-scheme.toml` sits at the workspace root and syncs by default (`permissions.sync`); `admin/roles.toml` and `admin/screens/` sync only when `admin.sync` names them. Grants and role members merge as sets, not as fields.

## Where it applies

- [sync-algorithm.md](../sync-algorithm.md)
