# 0016. Releases on GitHub, a download page on GitHub Pages, in-app updates

- **Status:** Accepted
- **Date:** 2026-12-18
- **Deciders:** mathiux (asked for the page and in-app updates), Claude

## Context

The owner asked for a page that presents Zenfy and always downloads the newest
version, hosted on GitHub Pages, and for the app to update itself with a
pop-up. Until now builds were unsigned CI artifacts kept for 14 days; there was
no GitHub release and no update path.

## Decision

- **Releases.** A tag `vX.Y.Z` runs `.github/workflows/release.yml`. It checks
  the tag against the version in `tauri.conf.json`, `package.json` and
  `Cargo.toml`, creates a draft release, builds desktop installers with
  `tauri-apps/tauri-action` and the Android APKs (arm64, armv7), and publishes
  the release only when all builds passed.
- **Download page.** `site/` is plain HTML, CSS and JS, deployed by
  `.github/workflows/pages.yml` to `https://devmathiux.github.io/Zenfy/`. It
  asks `api.github.com/.../releases/latest` for the newest release and points
  every button at its files, with the main button picked from the visitor's
  system. Without JavaScript or the API, links open `releases/latest`. No
  rebuild is needed per version.
- **Desktop updates.** `tauri-plugin-updater` reads
  `https://github.com/devMathiuX/Zenfy/releases/latest/download/latest.json`
  (made by tauri-action). Updates are signed with a minisign key; the public
  key is in `tauri.conf.json`, the private key is a repository secret.
  Updater archives are built only in the release workflow
  (`tauri.release.conf.json`), so pull request builds need no secret. Five
  seconds after start, and from Settings, the app checks; a pop-up offers
  "Update now" or "Later", shows download progress, installs and restarts
  (`tauri-plugin-process`). Windows installs in NSIS passive mode.
- **Android.** There is no Tauri updater on mobile. The app asks the GitHub
  API for the newest release and, if newer, the pop-up opens the download page.
  APKs are signed with a release keystore kept as repository secrets.
- **iOS.** No check: there is no public iOS build yet.

## Alternatives considered

- **Stable file names with `releases/latest/download/<name>` links only.**
  Works without JS, but needs re-uploads under a second name and can't show
  version or size. Kept as the no-JS fallback via the releases page instead.
- **Own update server.** More control, but hosting and a domain for no gain
  over GitHub Releases as the CDN.
- **Silent background updates.** The owner asked for a pop-up; asking first is
  also calmer and avoids restarts mid-transfer.

## Consequences

- Losing the updater private key or the Android keystore means installed apps
  can no longer update (desktop) or install over (Android). Both are backed up
  outside the repo; see `docs/RELEASING.md`.
- Builds are not code-signed for Windows SmartScreen or macOS Gatekeeper yet
  (needs paid certificates); users see a warning on first install. Updates
  still verify Zenfy's own signature.
- Linux in-app updates apply to the AppImage; `.deb`/`.rpm` users update with
  a new download.
- Test APKs signed with the throwaway test key must be uninstalled once before
  installing a release APK.
- GitHub's unauthenticated API allows 60 requests per hour per IP; the page
  and the Android check each make one request per visit or start.
