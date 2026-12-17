# 0016. Draft releases from tags, optional signing from secrets

- **Status:** Accepted
- **Date:** 2026-12-17
- **Deciders:** Claude (the owner asked not to wait on decisions)

## Context

Phase 5 needs a release pipeline. Publishing a release is public and hard to
take back, and signing needs keys that only the owner can create (Android
keystore, Apple Developer ID, Windows certificate). The master spec forbids
committing secrets or signing keys.

## Decision

- A `v*` tag runs `.github/workflows/release.yml`, which builds every artifact
  and creates a **draft** release with `SHA256SUMS.txt`. A person publishes it.
- Each platform signs only when its secrets are set; otherwise its files are
  marked `-unsigned`. Keys live in GitHub Actions secrets and, for Android, only
  in the runner's temp folder while signing.
- iOS is not in the release until an Apple developer account and provisioning
  profile exist; Windows signing is not wired yet.
- `docs/RELEASING.md` is the checklist and lists every secret.

## Alternatives considered

- **Publish releases automatically.** Faster, but a broken or unsigned build
  would go public before anyone looked.
- **Require signing to release.** Blocks every release on the owner buying
  certificates; unsigned pre-releases are still useful for testing.

## Consequences

- The owner decides when to create signing keys and add secrets; until then,
  releases are clearly marked unsigned.
- The Android key must never change once a signed APK is public.
