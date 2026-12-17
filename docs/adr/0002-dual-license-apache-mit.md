# 0002. License under Apache-2.0 OR MIT

- **Status:** Accepted
- **Date:** 2026-12-17
- **Deciders:** mathiux (owner)

## Context

Zenfy is free and open source, and its protocol should be easy for anyone to
implement. The Rust ecosystem convention is dual Apache-2.0/MIT licensing.

## Decision

All code in this repository is licensed under **Apache-2.0 OR MIT**, at the
user's option. Brand assets in `brand/` are covered by the same licenses for
the files themselves, but the "Zenfy" name and logo are not licensed as
trademarks (see `brand/GUIDELINES.md` once written).

Contributions are accepted under the same dual license (inbound = outbound),
with no CLA.

## Alternatives considered

- **GPL-3.0 / MPL-2.0:** stronger copyleft, but friction for embedding the
  core crates and for app-store-style redistribution later.
- **MIT only:** lacks Apache-2.0's explicit patent grant.

## Consequences

Dependencies must use licenses compatible with redistribution under both;
`deny.toml` enforces an allow-list. Bundled fonts (Manrope, JetBrains Mono) are
SIL OFL 1.1, which is compatible for bundling and is listed in the app's
about/licenses screen.
