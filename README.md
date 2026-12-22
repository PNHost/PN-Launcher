<p align="center"><img src="assets/icon.png" width="120" alt="PN Launcher"></p>

<h1 align="center">PN Launcher</h1>

<p align="center">A modern, animated Minecraft: Java Edition launcher for <a href="https://planetnation.org">Planet Nation</a>, powered by <a href="https://prismlauncher.org">Prism Launcher</a>.</p>

---

## Features

| | |
|---|---|
| **Log in with Planet Nation** | OAuth 2.0 / OpenID Connect with PKCE. No password, client secret or API key is ever stored in the launcher. |
| **Every Java Edition version** | Releases, snapshots, Beta, Alpha and experiments, with Fabric, Quilt, Forge or NeoForge. |
| **Content like Prism Launcher** | Open an instance to see its mods, resource packs and shaders, with names, sources and on/off switches. **Download** them into that instance (filtered to its version and loader, with a version per project, multi-select, and Review & install with dependencies), then **Check for updates** and **Update all**. Metadata is written in Prism's own format, so Prism sees the same thing. |
| **Mod compatibility check** | Before you play and after every install, the launcher reads each mod's own metadata (Fabric, Quilt, Forge and NeoForge, including mods bundled inside other mods) and reports missing or wrong-version dependencies, mods that break each other, duplicates, wrong-loader mods and mods for another Minecraft version, each with a one-click fix. While you pick mods, Modrinth's and CurseForge's "incompatible" data is checked too. |
| **Maps, schematics & datapacks** | Download maps straight into an instance's worlds (Planet Nation and CurseForge), schematics for **Litematica** and **WorldEdit** (Planet Nation, with a live 3D preview), and datapacks into the world you choose (Planet Nation, Modrinth and CurseForge). |
| **Planet Nation, Modrinth & CurseForge** | Browse and install modpacks, mods, shaders and resource packs from all three in one place. The right file for your instance's version and loader is picked automatically, and required dependencies come along. CurseForge goes through Planet Nation, so no API key ships in the launcher. |
| **Multiple Minecraft accounts** | Switch which Microsoft account you play as from the sidebar. |
| **Skins & capes** | Upload a skin, switch classic/slim arms, wear any skin from the Planet Nation Skin Library, and choose which cape to show, all without leaving the launcher. |
| **Server List** | Search the Planet Nation server list, then **Join**. The launcher matches or creates an instance for the server's version, or installs a modpack, and connects you. You can also list your own server. |
| **Game Hosting** | Start, stop and restart your Planet Nation game servers, see live CPU, RAM and disk, use the live console, browse and download files, and make backups. You connect through the panel's own Planet Nation SSO. |
| **Servers on this PC** | Host a server on your own computer from the Hosting page (**This PC**): Vanilla, Paper, Purpur, Folia, Fabric, Quilt, Forge or NeoForge, plus **Velocity** and **BungeeCord** proxies (with a built-in editor for `velocity.toml` / `config.yml`). Vanilla, Paper, Purpur, Folia, Velocity and BungeeCord jars come from Planet Nation's server jar mirror (hash-checked), falling back to Mojang, PaperMC and PurpurMC; Fabric, Quilt, Forge and NeoForge come from their official sources, and the right Java is picked or downloaded from Eclipse Adoptium. Live console, CPU/RAM, an editor for every `server.properties` setting with a server list preview, server icon, backups (create, restore, delete), a **Players** tab (who's online, people who joined before, whitelist, operators, player and IP bans, kick), copy mods from an instance (client-only mods are left out), LAN address, and one-click **Play on this server**. |
| **Plugins** | Search and install Paper/Purpur/Spigot/Bukkit/Folia and Velocity/BungeeCord plugins from **Modrinth** and **Planet Nation**, for servers on this PC and for Planet Nation panel servers (Hosting → Plugins). Required Modrinth dependencies come along; installed plugins can be disabled or removed. |
| **Auto update** | The launcher updates itself from GitHub Releases: new versions download in the background and install when no game or server is running, then the launcher restarts. Turn it off in Settings → Launcher updates to just be notified, and check by hand any time. Updates are signed and verified. |
| **Panel server settings** | For Planet Nation panel servers: the same `server.properties` editor and server icon (Hosting → Properties), and backups you can create, restore, lock, download or delete. |
| **Live game state** | Instances show **Starting… → Running**, with a Stop button. Joining a server while that instance is already open offers to restart and join. |
| **Modern UI** | Dark, glassy design with page transitions, animated backgrounds, skeleton loading and micro-interactions. |

## How it fits together

```
┌──────────────── PN Launcher (Tauri) ────────────────┐
│  Svelte 5 UI  ──IPC──▶  Rust core                    │
│                         ├─ auth.rs    Planet Nation OIDC + PKCE, keychain
│                         ├─ panel.rs   Panel SSO session, client API, live console
│                         ├─ prism.rs   Instances, versions, launching
│                         └─ content.rs Downloads, .mrpack installer
└──────────────────────────────┬───────────────────────┘
                               │  prismlauncher -d <data> -l <instance> [-s server]
                               ▼
                      Prism Launcher (engine)
                      Microsoft accounts · Java · libraries · mod loaders · game process
```

Prism Launcher does the heavy lifting: Microsoft account sign-in, Java runtimes, libraries and assets, and mod loaders. PN Launcher keeps its own Prism data folder, creates instances in Prism's on-disk format, and starts the game through Prism's command line. See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Getting started (development)

Requirements: **Node 20+**, **Rust 1.80+**, and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS. You also need **Prism Launcher**, either installed (system package, Flatpak, or the Windows/macOS installer) or bundled into `src-tauri/resources/prism/`.

```bash
npm install
npm run tauri dev        # run the desktop app
npm run dev              # UI only, in a browser, with a mock backend
npm run tauri build      # build installers
```

On Debian/Ubuntu/Zorin:

```bash
sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev pkg-config
```

Before the first real sign-in, register the launcher with Planet Nation. See [docs/PLANET-NATION-SETUP.md](docs/PLANET-NATION-SETUP.md).

## Releasing

Push a tag like `v0.1.16`. The build workflow sets the app's version from the tag, builds every platform, signs the update files and publishes the release once all platforms are done. Installed launchers then update themselves. See [docs/RELEASING.md](docs/RELEASING.md) for the one-time signing key setup.

## Documentation

- [Releasing and auto update](docs/RELEASING.md): tags, the signing key, and how updates reach players.
- [Planet Nation setup](docs/PLANET-NATION-SETUP.md): register the login app and configure the client ID.
- [Security model](docs/SECURITY.md): what is and isn't stored, and why.
- [Architecture](docs/ARCHITECTURE.md): modules, IPC commands, data flow.
- [Building & releasing](docs/BUILDING.md): bundling Prism, CI, installers.
- [Panel add-on](panel-addon/README.md): the CurseForge relay installed on the game panel.
- [Panel SSO](docs/PANEL-SSO.md): installing and checking Planet Nation sign-in on the game panel.
- [Planet Nation APIs used](docs/API.md)

## License

GPL-3.0-or-later. Prism Launcher is © its contributors and is licensed under GPL-3.0. PN Launcher runs Prism as a separate, unmodified program.

Not affiliated with Mojang Studios or Microsoft. Minecraft is a trademark of Mojang Studios.
