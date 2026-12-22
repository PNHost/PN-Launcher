# Releasing and auto update

## Making a release

```bash
git tag v0.1.16 && git push origin v0.1.16
```

The **Build** workflow then:

1. Sets the app version from the tag (`v0.1.16` → `0.1.16`) in `tauri.conf.json` and `Cargo.toml`. The version in the repo stays `0.1.0`; only release builds get the real number.
2. Builds Windows, macOS and Linux, and signs the update files with the updater key.
3. Uploads everything, plus `latest.json`, to a draft release.
4. Publishes the release once all three platforms have finished. Publishing is what makes installed launchers see it, so a release that's missing a platform is never offered.

Use a higher version number every time; launchers only update to a newer version.

## One-time setup: the signing key

Tauri refuses updates that aren't signed with the key whose public half is in `src-tauri/tauri.conf.json` (`plugins.updater.pubkey`).

The private key is in `~/.tauri/pn-launcher-updater.key` on the maintainer's computer (no password). Add it to GitHub once:

1. Open **github.com/PNHost/PN-Launcher → Settings → Secrets and variables → Actions → New repository secret**.
2. Name: `TAURI_SIGNING_PRIVATE_KEY`. Value: the whole contents of `~/.tauri/pn-launcher-updater.key`.
3. Optionally add `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` with an empty value (not needed for a key without a password).

Without the secret, release (tag) builds fail with a "Signing key missing" error instead of publishing a release launchers can't update to. Builds of `main` and pull requests still work; they just contain no update files.

It must be a **repository** secret on the **Actions** page. Environment, Codespaces and Dependabot secrets aren't visible to the build.

Keep a backup of the private key somewhere safe. If it's lost, existing launchers can't verify new updates and must be reinstalled by hand once with a build that has a new public key.

## How launchers update

- Checks 20 seconds after start, then every 4 hours (Settings → Launcher updates → Check now checks right away).
- With **Install updates automatically** on (the default), the new version downloads in the background and installs as soon as no game, local server, server setup or backup is running. The launcher then restarts and says "Updated to …".
- With it off, the launcher shows a notification with **Update now**.
- Windows: the installer runs in passive mode (a progress bar, no questions).
- macOS and Linux AppImage: replaced in place, no prompts.
- Linux .deb: the system asks for the password once per update (installing a .deb needs root). Players who don't want that can use the AppImage.
