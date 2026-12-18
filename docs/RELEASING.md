# Releasing Zenfy

## One-time setup (owner)

1. **GitHub Pages:** Settings → Pages → Build and deployment → Source:
   **GitHub Actions**. The page is then at https://devmathiux.github.io/Zenfy/.
2. **Repository secrets** (Settings → Secrets and variables → Actions):

   | Secret | Value |
   |---|---|
   | `TAURI_SIGNING_PRIVATE_KEY` | contents of the updater private key file |
   | `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | its password |
   | `ANDROID_KEYSTORE_BASE64` | the release keystore, base64 encoded |
   | `ANDROID_KEYSTORE_PASSWORD` | keystore and key password |
   | `ANDROID_KEY_ALIAS` | key alias (`zenfy`) |

   Keep an offline backup of both keys. If the updater key is lost, installed
   desktop apps can't update; if the keystore is lost, Android users must
   uninstall to install a new version. The updater public key lives in
   `app/src-tauri/tauri.conf.json` (`plugins.updater.pubkey`); change it only
   together with the private key.

## Each release

1. Bump the version in `app/src-tauri/tauri.conf.json`, `app/package.json`
   and `app/src-tauri/Cargo.toml` (and `Cargo.lock`), merge to `main`.
2. Either open Actions → **Release** → **Run workflow** on `main` (it tags the
   version from `tauri.conf.json`), or tag and push:
   `git tag v0.2.0 && git push origin v0.2.0`.
3. The **Release** workflow builds everything into a draft and publishes it
   when all jobs pass. Edit the release notes on GitHub if needed: the in-app
   pop-up shows them.

Installed desktop apps see the update within seconds of their next start (or
via Settings → Check for updates); Android apps offer the download page.
