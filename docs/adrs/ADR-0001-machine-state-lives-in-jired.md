# ADR-0001: Machine state lives in .jired/

**Status:** accepted

## Decision

A workspace's machine state is in `.jired/` (`session.db`, `state.db`, `config.toml`, `logs/`, `lock`, `trusted-ca.pem`, `templates/`); the one exception is the shared credential file `creds.storage = user_config` keeps in the user's config directory.
