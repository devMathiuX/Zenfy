# Releasing Zenfy

Releases are built by `.github/workflows/release.yml` and land as a **draft**
GitHub release. Nothing is published until a maintainer reviews the draft and
presses **Publish**.

## Steps

1. Update `version` in `Cargo.toml` (workspace), `app/package.json`,
   `app/src-tauri/Cargo.toml` and `app/src-tauri/tauri.conf.json`. Add the
   changes to `CHANGELOG.md`.
2. Merge to `main` and wait for CI to pass.
3. Tag and push: `git tag v0.2.0 && git push origin v0.2.0`.
4. Wait for the **Release** workflow. It attaches:
   - CLI archives for Linux (x86_64, arm64), Windows and macOS (arm64, x86_64).
   - Desktop installers: `.deb`, `.rpm`, `.AppImage`, `.msi`, NSIS `.exe`, `.dmg`.
   - Android APKs, one per ABI.
   - `SHA256SUMS.txt`.
5. Check the draft: sizes against the budgets, a quick install on each OS.
   Files named `-unsigned` were built without signing secrets.
6. Publish the draft.

The workflow can also be started by hand (**Actions → Release → Run
workflow**) to get the files as artifacts without creating a release.

## Signing secrets

Each platform signs only when its secrets exist (repository **Settings →
Secrets and variables → Actions**). Never commit keys, certificates or
passwords to the repository.

| Platform | Secrets | Without them |
|---|---|---|
| Android | `ANDROID_KEYSTORE_BASE64` (`base64 -w0 release.jks`), `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`, `ANDROID_KEY_PASSWORD` | APKs named `-unsigned`; Android won't install them until signed |
| macOS | `APPLE_CERTIFICATE` (base64 `.p12`), `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD` (app-specific), `APPLE_TEAM_ID` | Unsigned `.dmg`; Gatekeeper asks users to allow it in System Settings |
| Windows | Not wired yet | Unsigned installers; SmartScreen warns on first run |
| iOS | Not wired yet (needs an Apple developer account and a provisioning profile) | No IPA in the release |

Keep the Android keystore safe and backed up: every later update must be
signed with the same key, or Android refuses to install it over the old one.
