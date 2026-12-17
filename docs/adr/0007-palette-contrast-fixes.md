# 0007. Adjust palette tokens to meet WCAG AA

- **Status:** Accepted
- **Date:** 2026-12-17
- **Deciders:** founding engineer (owner delegated)

## Context

The starting palette in the master spec asked to be validated against WCAG AA.
Measured contrast (see `brand/GUIDELINES.md`): `--zen-jade-deep` on paper is
4.43:1 and `--zen-error` on paper is 3.98:1, both under the 4.5:1 needed for
body text. White text on jade is 2.38:1.

## Decision

- `--zen-jade-deep`: `#1C7F6E` → **`#1A7A69`** (4.74:1 on paper). Visually
  indistinguishable from the original.
- `--zen-error`: `#D64545` → **`#C23E3E`** for light theme (4.71:1 on paper).
- New `--zen-error-dark`: **`#E57373`** for dark theme (5.93:1 on ink).
- Labels on jade fills use **ink** (6.77:1), never paper or white.
- Jade, ember and mist are never used as text on paper.

## Alternatives considered

- Keep the original values and use them only for large text: too easy to
  misuse in a design system.

## Consequences

`brand/GUIDELINES.md` is the source of truth for tokens; the app's CSS tokens
(Phase 2) are generated from it.
