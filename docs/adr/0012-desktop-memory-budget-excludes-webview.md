# 0012. Budget desktop idle memory for the Zenfy process, report the webview separately

- **Status:** Accepted
- **Date:** 2026-12-17
- **Deciders:** Claude (recommended option; the owner asked not to wait on
  decisions and can still change it)

## Context

The master spec (§3) sets desktop idle RAM at ≤ 60 MB "including the
webview". Phase 2 measurements (`bench/README.md`) show:

| OS | Total idle (app + system webview) | Zenfy process alone |
|---|---|---|
| Linux (WebKitGTK) | ≈ 70 MiB private | ≈ 25–37 MiB private |
| Windows (WebView2) | 97–101 MiB private | not measured yet |
| macOS (WKWebView) | 136 MiB RSS | not measured yet |

Most of the total is the system webview that Tauri uses to draw the UI. Zenfy
can't shrink it: the engine starts its own processes (6 on Windows) with their
own caches. An empty Tauri window costs about the same. The spec also requires
Tauri, so "≤ 60 MB including the webview" can't be met without breaking
another requirement.

## Decision

We will apply the 60 MB idle budget to Zenfy's own process (the Rust core plus
the Tauri host). The system webview's processes are measured and reported next
to it on every OS, but are not part of the pass/fail budget.

The measurement scripts (`bench/app/measure.ps1`, `bench/app/measure-macos.sh`
and the Linux `/proc` method in `bench/README.md`) report both numbers.

## Alternatives considered

- **Raise the budget to 150 MB, counting everything.** Met today on every OS,
  but it puts no pressure on the part Zenfy controls.
- **Keep 60 MB including the webview and mark it missed.** Honest, but a target
  that can't be met with the required stack stops being useful.
- **Replace the webview with a native or immediate-mode UI.** Would meet the
  number, but contradicts the spec's Tauri + Svelte choice and the mobile plan.

## Consequences

- Linux meets the budget today (25–37 MiB). Windows and macOS need the new
  app-only numbers from the next **App bundles** run.
- Total memory stays reported in every benchmark, so a webview regression
  is still visible.
- UI work must still keep the page light (no large bundled fonts, images or
  frameworks), because the webview's share grows with what the page loads.
