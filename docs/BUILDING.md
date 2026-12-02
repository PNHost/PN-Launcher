# Building & releasing

## Local

```bash
npm install
npm run tauri dev           # desktop app with hot reload
npm run tauri build         # installers in src-tauri/target/release/bundle/
```

Linux prerequisites (Debian/Ubuntu/Zorin):

```bash
sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev pkg-config libdbus-1-dev
```

During development the launcher uses the Prism Launcher already on your machine: Flatpak, a system package, or the Windows/macOS install. Set `PN_PRISM=/path/to/prismlauncher` to use a specific binary, or `PN_LAUNCHER_HOME=/some/dir` to use a separate data folder.

## Bundling Prism Launcher

Release builds ship Prism inside the installer, in `src-tauri/resources/prism/`, so players don't install anything else:

| OS | What goes in `resources/prism/` |
|---|---|
| Windows | Contents of `PrismLauncher-Windows-MSVC-Portable-<ver>.zip` (`prismlauncher.exe` + DLLs) |
| Linux | `PrismLauncher.AppImage` (renamed from `PrismLauncher-Linux-x86_64.AppImage`) |
| macOS | `Prism Launcher.app` from `PrismLauncher-macOS-<ver>.zip` |

CI (`.github/workflows/build.yml`) downloads the latest Prism release automatically. Prism is GPL-3.0. Shipping it unmodified next to PN Launcher, which is also GPL-3.0, meets the license as long as the source links stay in the README.

## CI / releases

1. *(Optional)* The official client ID is built in. To override it, add a repository **variable** (not a secret) named `PN_CLIENT_ID`.
2. Push to `main`: builds run for Linux, Windows and macOS, and installers are uploaded as workflow artifacts.
3. Push a tag such as `v0.1.0`: a **draft GitHub Release** is created with all installers. Review it, then publish.

Code signing (Windows Authenticode, macOS notarization) and the Tauri auto-updater can be added later. They need signing certificates stored as repository **secrets**. These are build-time secrets only and never ship inside the app.
