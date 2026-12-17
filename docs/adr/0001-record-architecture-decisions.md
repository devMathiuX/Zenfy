# 0001. Record architecture decisions

- **Status:** Accepted
- **Date:** 2026-12-17
- **Deciders:** mathiux (owner), founding engineer

## Context

Zenfy is built in phases by a small team with AI assistance. Decisions about
protocol, security and platform trade-offs must survive between sessions and be
reviewable by outside implementers of the protocol.

## Decision

We will record every non-obvious decision as an ADR in `docs/adr/`, numbered
sequentially, using `0000-template.md`. An ADR is never edited after it is
accepted except to change its status; a new ADR supersedes it instead.

## Alternatives considered

- **Decisions in PR descriptions only:** hard to find later, lost on squash.
- **A single DECISIONS.md:** grows unreadable and invites silent edits.

## Consequences

Each PR that makes a non-obvious choice adds an ADR. Reviewers can reject a PR
that changes behaviour covered by an ADR without superseding it.
