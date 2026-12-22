# Security model

**Goal:** the launcher stores no API keys or other secrets that someone could take and reuse. All access goes through the **Planet Nation Login** service.

## What is stored, and where

| Data | Where | Why |
|---|---|---|
| Planet Nation **refresh token** | OS keychain (Windows Credential Manager, macOS Keychain, Secret Service on Linux) | Keeps you signed in. It rotates on every use and you can revoke it at <https://planetnation.org/account/apps/>. |
| Planet Nation **access token** | Memory only | Lasts 1 hour and is never written to disk. |
| Game panel **session** | Memory only | Comes from the panel's own Planet Nation SSO. Ends when the launcher closes or you sign out. |
| Planet Nation web session (cookies) | The sign-in webview's private data folder | Lets you sign in once and then reach the panel silently, like a browser. Cleared on **Sign out** via `/oauth/logout`. |
| Minecraft / Microsoft account tokens | Prism's `accounts.json` (the game engine's account file) | Microsoft sign-in happens in PN Launcher with Microsoft's device-code flow: the password is typed only on microsoft.com. The tokens are written to the engine's account file in Prism's format, so the game can use and refresh them. Prism Launcher's public Microsoft app ID is used by default (override with `PN_MSA_CLIENT_ID`). The UI never receives these tokens. PN Launcher reads profile names and UUIDs for display. For **skin and cape changes only**, it reads that account's short-lived Minecraft access token (valid about 24 h) and sends it in one request to Mojang's official `api.minecraftservices.com`. The token never reaches the UI and is never logged or copied. |

What is **never** stored or shipped:

- No **client secret**. The launcher is a *public client* (type "Browser or mobile app") and uses PKCE (S256).
- No **Pterodactyl API key** (`ptlc_…`). Panel access uses the session the panel creates after Planet Nation SSO.
- No **CurseForge API key**. CurseForge requests go through Planet Nation's relay on the panel (`/api/launcher/curseforge/*`, see `panel-addon/`). It keeps the key server-side and only answers requests carrying a valid Planet Nation access token. Modrinth needs no key.
- No **Pastebin API key**. Sharing a log uses Planet Nation Pastebin's anonymous API (30 pastes an hour per user is plenty). A key can't be kept secret in a public app, and it isn't needed.
- No passwords. People type them only on planetnation.org.

## Sharing logs

The Console's **Upload** button sends the shown log or crash report to `planetnation.org/api/pastes`, but only after the user confirms and picks an expiry. Before upload, the home-folder path (which contains the OS user name) is replaced with `~`, and token-like strings (JWTs, `--accessToken …`, `Session ID is token:…`) are removed. Anyone with the link can read the paste until it expires.

## Sign-in flow

1. The launcher creates a random `state`, `nonce` and PKCE `code_verifier`.
2. A separate window opens `https://planetnation.org/oauth/authorize?...&code_challenge=…&code_challenge_method=S256`.
3. Planet Nation redirects to `org.planetnation.launcher:/callback?code=…&state=…&iss=…`. The window **intercepts this navigation**, so the URL is never loaded.
4. The launcher checks `state` and `iss`, then exchanges the code at `/oauth/token` with the `code_verifier`. A stolen code is useless without the verifier.
5. `/oauth/userinfo` identifies the user by `sub`, never by username or email.

## Window isolation

Tauri capabilities (`src-tauri/capabilities/default.json`) grant IPC **only to the `main` window**. The sign-in and panel SSO windows load remote pages and **cannot call any launcher command**. Links in descriptions open in the system browser. The main window's Content Security Policy only allows scripts from the app itself.

## Panel access

`panel_request` only proxies paths that start with `/api/client`, and rejects `..` and absolute URLs. The live console connects to Wings with the short-lived token from `/api/client/servers/{id}/websocket` and refreshes it when Wings sends `token expiring`.

If the panel account uses two-factor authentication, the panel refuses Planet Nation SSO (by design, see the panel docs). The launcher then shows the panel's message instead of bypassing it.

## Downloads

- Only `https://` URLs are downloaded.
- File names are sanitized. Modpack (`.mrpack`) paths are checked against directory traversal, and every file's **SHA-1** is verified against the pack index.
- If a "download" turns out to be a web page, it opens in the browser instead of being saved.

## Servers on this PC

- Vanilla, Paper, Purpur, Folia, Velocity and BungeeCord jars come from Planet Nation's jar mirror (`planetnation.org/api/jars`), and each one is checked against the mirror's SHA-1/SHA-256 before use. If the mirror doesn't have the version, or the download or hash check fails, the official source is used instead: `piston-meta.mojang.com` (Vanilla), `fill.papermc.io` (Paper), `api.purpurmc.org` (Purpur), `fill.papermc.io` (Folia, Velocity), `ci.md-5.net` (BungeeCord). Modded servers use `meta.fabricmc.net`, `meta.quiltmc.org`, `maven.minecraftforge.net` and `maven.neoforged.net`. Java comes from `api.adoptium.net` when no installed Java fits. None of these need an API key.
- The Minecraft EULA must be accepted by you in the New server dialog before `eula.txt` is written.
- Servers listen on the port you choose (all network interfaces, as Minecraft does). PN Launcher doesn't open router ports or change the firewall. Online mode is on by default.
- Backups stay on this computer in the launcher's data folder. Restoring only writes inside that server's folder (zip paths are checked) and never replaces `server.json`.
- On panel servers the launcher can only write `server.properties` and upload `server-icon.png` (checked to be a 64×64 PNG) directly; everything else goes through the panel's own API with your Planet Nation session. `rcon.password` is shown masked and is only stored in the server's own `server.properties`.
- When the launcher quits, every running server gets `stop` (so the world saves) and is killed only if it hasn't stopped within 25 seconds.

## Launcher updates

- Updates come only from this repository's GitHub releases and are installed only if their signature matches the public key built into the launcher. The private signing key lives only in the repository's Actions secrets and on the maintainer's computer, never in the repo or the app.
- Nothing about the user is sent when checking: it's a plain download of `latest.json`.
- On Linux .deb installs, the system's own password prompt (pkexec) is used; the launcher never sees the password.

## Reporting

Please report vulnerabilities privately to a Planet Nation admin.
