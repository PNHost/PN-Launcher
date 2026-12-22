# Architecture

PN Launcher is a [Tauri 2](https://v2.tauri.app) app with a **Svelte 5** front end and a **Rust** core. **Prism Launcher** acts as the game engine.

## Repository layout

```
src/                     Svelte UI
  App.svelte             Shell: background, title bar, sidebar, page transitions
  lib/bridge.ts          Typed IPC calls to Rust (+ browser mock fallback)
  lib/pn.ts              Planet Nation public APIs (read-only, called directly)
  lib/app.svelte.ts      Global state: user, instances, toasts, downloads
  lib/format.ts          Escaping, Markdown, MOTD (&-codes) and ANSI console colours
  pages/                 Home, Instances, Browse, Servers, Hosting, Settings
  components/            Modal, CreateInstance, InstancePicker, Toasts, …
src-tauri/
  src/auth.rs            Planet Nation OIDC (PKCE), keychain, refresh/revoke
  src/panel.rs           Panel SSO session, /api/client proxy, Wings console
  src/prism.rs           Locate Prism, instance CRUD, versions, launch
  src/content.rs         Content downloads, Modrinth .mrpack installer
  src/localserver.rs     Servers on this PC: official server jars, Java, process & console
  src/config.rs          Endpoints and build-time overrides (no secrets)
  capabilities/          IPC permissions (main window only)
  resources/prism/       Bundled Prism (filled by CI)
```

## Who calls what

| Feature | Called from | Endpoint |
|---|---|---|
| Server list, mods, shaders, resource packs, modpacks, changelog, skins | UI (`fetch`, CORS is open) | `planetnation.org/api/*` |
| Sign-in | Rust | `/oauth/authorize`, `/oauth/token`, `/oauth/userinfo`, `/oauth/revoke`, `/oauth/logout` |
| Game panel | Rust (session in memory) | `client.planetnation.org/api/client/*` + Wings websocket |
| Minecraft versions & loaders | Rust | `meta.prismlauncher.org/v1/*` |
| Modrinth search & files | UI (`fetch`, CORS is open, no key) | `api.modrinth.com/v2/*` |
| CurseForge search & files | Rust, with the Planet Nation access token | `client.planetnation.org/api/launcher/curseforge/*` (panel relay) |
| Skins & capes | Rust, with the account's Minecraft token from Prism | `api.minecraftservices.com/minecraft/profile/*` |
| Server plugins | UI (`fetch`, no key) for search; Rust for downloads | `planetnation.org/api/plugins`, `api.modrinth.com/v2/search` (`project_type:plugin`) |
| Plugin upload to a panel server | Rust, panel session | `GET /api/client/servers/<id>/files/upload` → signed Wings URL (`files` multipart, `directory=/plugins`) |
| Local server software | Rust | Vanilla/Paper/Purpur: `planetnation.org/api/jars/<project>?version=<mc>` first, then `piston-meta.mojang.com`, `fill.papermc.io/v3`, `api.purpurmc.org/v2`. Modded: `meta.fabricmc.net/v2`, `meta.quiltmc.org/v3`, `maven.minecraftforge.net`, `maven.neoforged.net` |
| Java for local servers | Rust (only when no installed Java fits) | `api.adoptium.net/v3/binary/latest/<major>/ga/…/jre` |
| Running games | Rust (process scan every 2 s) | Java processes whose command line points into `<data>/prism/instances/<id>` |
| Launch / import / accounts | Rust → Prism CLI | `prismlauncher -d … -l <id> [-s host:port]`, `-I <archive>` |

## Prism integration

- **Location order:** `PN_PRISM` env var, the bundled `resources/prism/`, `prismlauncher` on `PATH`, standard install folders, then Flatpak `org.prismlauncher.PrismLauncher` (run with `--filesystem=<data>`).
- **Data folder:** `<OS data dir>/PNLauncher/prism`, passed with `-d`, so PN Launcher never touches a user's own Prism setup. On first run a `prismlauncher.cfg` is written so Prism skips its setup wizard and stays in the background.
- **Instances** are written in Prism's format:
  - `instance.cfg`: `InstanceType=OneSix`, `name=…`
  - `mmc-pack.json`: components `net.minecraft`, plus `net.fabricmc.intermediary` and `net.fabricmc.fabric-loader`, or `org.quiltmc.quilt-loader`, or `net.minecraftforge`, or `net.neoforged`. Prism resolves the remaining dependencies (LWJGL, etc.) on first launch.
- **No Prism windows:** on every launch the launcher sets `ShowConsole=false`, `ShowConsoleOnError=false` and `AutoCloseConsole=true`, and it never asks Prism to launch an instance that's already running (which would open Prism's console). Crashes are detected from new files in `crash-reports/` and shown in the launcher's own console.
- **Launching:** `-l <id>`, with `-s <address>` to join a server directly.
- **Maps** are extracted into `saves/<name>`; the world root is found by its `level.dat`. A map's resource pack, if it has one, goes into `resourcepacks/`. **Schematics** are saved by format: `.litematic` and `.nbt` go in `schematics/` (Litematica), and `.schem` and `.schematic` go in `config/worldedit/schematics/` (WorldEdit). **Datapacks** go into `saves/<world>/datapacks/`. Modrinth datapacks use the project's `datapack` loader builds.
- **Modpacks:** Modrinth `.mrpack`, CurseForge (`manifest.json`, files via the Planet Nation relay) and Prism/MultiMC exports are all installed by the launcher itself. Prism's import window is never used.

## Servers on this PC

- **Folder:** `<OS data dir>/PNLauncher/servers/<id>/`, with `server.json` (type, versions, memory, port, how to start), plus the normal server files.
- **Setup** runs in the background and streams into the server console:
  - **Vanilla, Paper, Purpur, Folia, Velocity, BungeeCord** first try Planet Nation's jar mirror (`/api/jars/<project>?version=<mc>`), verify the file against its hash (40 hex = SHA-1, 64 hex = SHA-256), and record the build. Paper/Purpur version lists come from the mirror too (paged by 100; `-rc`/`-pre` versions hidden). If the mirror lacks the version or the download/hash fails, the official source below is used and the console says so.
  - **Vanilla:** `downloads.server` from Mojang's version JSON → `server.jar`.
  - **Paper, Folia, Velocity:** Fill v3 `<project>/versions/<v>/builds/latest` → `downloads["server:default"]`.
  - **BungeeCord:** the latest successful build from SpigotMC's CI (`ci.md-5.net`).
  - **Proxies** (Velocity, BungeeCord): the version is the proxy's own, Java 21 is used, and `end` stops them. Velocity gets `--port <port>`, which overrides `velocity.toml`. BungeeCord's port is written into `config.yml` (`listeners[].host` and `query_port`) before every start; a new server gets a minimal `config.yml` that BungeeCord fills in. Their config file can be edited in the launcher. Ready lines: Velocity `Done (…)!`, BungeeCord `Listening on /…`.
  - **Purpur:** `/v2/purpur/<mc>/latest/download`.
  - **Fabric:** the ready-made launcher jar `/v2/versions/loader/<mc>/<loader>/<installer>/server/jar`.
  - **Quilt:** the official installer, `install server <mc> <loader> --download-server`.
  - **Forge / NeoForge:** the official installer with `--installServer`. New versions start with `@libraries/…/unix_args.txt` (`win_args.txt` on Windows), old Forge with its `forge-*.jar`. Old Forge version names (`1.7.10-10.13.4.1614-1.7.10`) are looked up in Forge's `maven-metadata.xml`. NeoForge 1.20.1 uses the `net.neoforged:forge` coordinates.
- **Java:** the major version comes from Mojang's `javaVersion.majorVersion`. The launcher looks in its own `java/` folder, Prism's `java/` folder, `JAVA_HOME` and `PATH`, preferring the exact major (or the closest newer one for Java 17+). If none fits it downloads a Temurin JRE (8, 11, 17, 21 or 25).
- **Running:** `java -Xms… -Xmx… -jar <jar> nogui` with stdin/stdout piped. The console shows output live (last 1500 lines kept), commands go to stdin, the state changes to *Online* on the `Done (…)! For help` line. Stop sends `stop` and kills the process after 45 s. The port is checked before starting.
- **server.properties:** `src/lib/serverprops.ts` lists every vanilla key with its type, default and range. The file is read as text, parsed with Java properties escaping (`\:`, `\uXXXX`), and only changed keys are written back; comments, order and unknown keys (shown under *Other*) stay as they are. Non-ASCII is written as `\uXXXX` so old servers read `§` codes correctly. The same editor works on panel servers through `files/contents` and `panel_write_file` (`files/write`, plain-text body). Saving `server-port` updates the launcher's port.
- **Server icon:** the picked image is centre-cropped and scaled to 64×64 in the UI (pixel art without smoothing) and saved as `server-icon.png`; Rust checks it's a 64×64 PNG. On the panel it's uploaded with the signed upload link and read back through `files/download`.
- **Players** (`serverplayers.rs`, Minecraft servers only, not proxies): who's online comes from the console's `<name> joined/left the game` lines (chat lines are `<name> text`, so chat can't fake one) and resets when the server starts or stops; the `local-server-players` event updates the tab live. "Joined before" is `usercache.json`. While the server runs, actions are console commands (`whitelist add`, `op`, `ban`, `ban-ip`, `kick` …) and the toast shows the server's own reply. While it's stopped, the launcher edits `whitelist.json`, `ops.json`, `banned-players.json`, `banned-ips.json` and `white-list` in `server.properties` itself, the way the server would: the UUID comes from `usercache.json`, else Mojang's profile API (online mode), else the offline-mode UUID (v3 of `OfflinePlayer:<name>`). New ops get `op-permission-level`. Names are checked (`^\.?[A-Za-z0-9_]{1,16}$`, the dot is for Bedrock players via Floodgate) and IPs parsed before anything reaches the console.
- **Backups:** zips in `server-backups/<id>/backup-<ms>.zip` (beside the servers folder, so backups never contain backups). They hold everything except the server software and things it re-creates: root `*.jar`, `libraries/`, `versions/`, `cache/`, `logs/`, `crash-reports/`, `server.json`, `session.lock`. While a server is online the launcher sends `save-off` and `save-all flush`, waits for `Saved the game` (30 s max), zips, then `save-on`. Restoring needs the server stopped: each top-level file or folder in the backup replaces the current one; anything not in the backup is left alone. Deleting a server deletes its backups. Panel backups use the panel's backup API (create, `restore` with optional `truncate`, `lock`, `download`, delete) and show the server's backup limit.
- **Mods:** *Copy mods from an instance* copies enabled jars, leaving out client-only mods (`"environment": "client"` in `fabric.mod.json`/`quilt.mod.json`, `clientSideOnly=true` in NeoForge `mods.toml`).

## Plugins

- **Sources:** Planet Nation `/api/plugins?q=&version=` (filtered to platforms the server can run) and Modrinth search with `project_type:plugin` plus the server's loaders. Paper loads `paper`, `spigot`, `bukkit`; Purpur also `purpur`; Folia only `folia`; Velocity `velocity`; BungeeCord `bungeecord` and `waterfall`.
- **Install:** Modrinth picks the newest release for those loaders and the Minecraft version, then adds required dependencies (skipping ones whose jar is already there). A dependency with no matching build is reported.
- **This PC:** jars go to `servers/<id>/plugins/`; disabling renames to `.jar.disabled`.
- **Panel servers:** the launcher downloads the jar (https, 200 MB max) and uploads it through the panel's own signed upload link, like the panel's file manager does. Listing, removing and disabling use the panel's file API (`files/list`, `files/delete`, `files/rename`) in `/plugins`. The server's software and Minecraft version are guessed from its egg name and startup variables (`MINECRAFT_VERSION`, …) and can be changed in the browser.

## Content (like Prism Launcher)

- **Download into an instance** (Instances → an instance → *Download mods/resource packs/shaders*): results are filtered to the instance's Minecraft version and loader. You pick a version per project and queue several, then **Review & install** adds required dependencies the instance doesn't already have.
- **Metadata:** each Modrinth/CurseForge install writes `<folder>/.index/<slug>.pw.toml` in Prism's packwiz format (`[update.modrinth] mod-id/version` or `[update.curseforge] project-id/file-id`, plus a SHA-512/SHA-1 hash). Prism and PN Launcher both read these, so names, sources and updates work in either app.
- **Compatibility:** `check_mods` reads `fabric.mod.json`, `quilt.mod.json` and `META-INF/(neoforge.)mods.toml` from every enabled jar, including jar-in-jar mods (`META-INF/jars`, `META-INF/jarjar`). It evaluates the declared ranges: Fabric/Quilt semver predicates and Forge's Maven ranges, against the instance's Minecraft and loader versions and the other mods. It runs automatically on the Mods tab, after installs, and before Play. Fixes are verified: **Get <mod>** tries the build the dependent mod's author pinned on Modrinth (`dependencies[].version_id`), then versions matching the declared range, newest first. **Find compatible versions** tries a newer version of the other mod, then older versions of the one declaring the clash. Every attempt is re-checked against the real jars, and the original file is restored if nothing fits. Dependencies pulled in while installing also use the pinned build.
- **Fabric API:** new Fabric and Quilt instances get the Fabric API build for their Minecraft version. Quilt instances use Quilted Fabric API where it exists, otherwise Fabric API. Changing an instance's Minecraft version swaps Fabric API for the matching build. In the compatibility check, requirements on Fabric API's ~40 parts (`fabric-*-v1` …) are grouped into one "needs Fabric API" problem, and mods built for another Minecraft version get a **Get version for …** fix. Quilt instances also see Fabric builds when downloading mods. When planning an install, Modrinth `incompatible` and CurseForge relation type 5 are checked against the instance and the other selections.
- **Updates:** Modrinth uses `POST /v2/version_files/update` (by file hash, one request). CurseForge checks the newest matching file per project through the Planet Nation relay. **Update all** replaces the old file and its metadata.
- **Modpacks:** Modrinth `.mrpack` packs install natively. CurseForge and other formats go to Prism's importer. You can choose the modpack version before installing.

## Launcher updates

- `appupdate.rs` uses `tauri-plugin-updater` with `https://github.com/PNHost/PN-Launcher/releases/latest/download/latest.json`. The public key in `tauri.conf.json` verifies every download; unsigned or wrongly signed files are refused.
- **Schedule:** first check 20 s after start, then every 4 h, while auto update is on (`launcher.json` in the data folder, default on). The setting can be changed in Settings; Check now works either way.
- **Auto update on:** download in the background (progress on the `app-update` event), then wait until no game (`prism::any_running`), local server, server setup or backup (`localserver::any_busy`) is running, then install and restart. Windows runs the installer in passive mode (progress bar, no questions). macOS and the Linux AppImage are replaced in place. The Linux .deb is installed with `pkexec dpkg -i`, which shows the system password prompt; if it's cancelled, that version isn't retried automatically, and Settings shows Install now.
- **Auto update off:** the user is told a version is available, with an Update now button.
- **After an update:** `launcher.json` remembers the version updated from, so the next start shows "Updated to …" with a What's new link.
- Development builds check but never install.

## IPC commands

| Command | Purpose |
|---|---|
| `pn_restore`, `pn_login`, `pn_logout`, `pn_user` | Planet Nation account |
| `panel_status`, `panel_connect`, `panel_disconnect`, `panel_request` | Game panel |
| `console_open`, `console_send`, `console_close` | Live console; events arrive on `panel-console` |
| `prism_info`, `mc_accounts`, `open_prism` | Engine & Minecraft accounts |
| `mc_versions`, `loader_versions` | Every Java version and its loader versions |
| `list_instances`, `create_instance`, `rename_instance`, `delete_instance`, `open_instance_folder` | Instances |
| `list_instance_content`, `remove_instance_content`, `toggle_instance_content` | Mods / packs / shaders in an instance, with Prism `.index` metadata; enable/disable uses Prism's `.disabled` suffix |
| `launch_instance` | Start the game (optionally joining a server, as a chosen account, or restarting a running game); events arrive on `game-state` (`launching`, `running`, `stopped`) |
| `running_instances`, `stop_instance` | Running games and closing them |
| `mc_accounts`, `mc_profile`, `mc_skin_upload`, `mc_skin_url`, `mc_skin_reset`, `mc_cape` | Minecraft accounts, skins and capes |
| `cf_request` | CurseForge via the Planet Nation relay |
| `msa_start`, `msa_cancel`, `msa_remove`, `msa_set_default`, `msa_refresh` | Microsoft accounts (device-code sign-in); progress arrives on `msa-progress` |
| `install_map`, `install_schematic`, `list_schematics`, `remove_schematic`, `install_datapack`, `list_datapacks`, `remove_datapack` | Maps, schematics and per-world datapacks |
| `check_mods` | Mod compatibility report (missing/version/breaks/conflicts/duplicate/loader/minecraft) |
| `upload_log` | Share a log or crash report to Planet Nation Pastebin (redacted, gzipped, no API key) |
| `game_log`, `list_logs`, `read_log` | Built-in game console (live `logs/latest.log`), old logs and crash reports |
| `list_worlds`, `list_screenshots`, `delete_screenshot`, `open_game_folder` | Worlds, screenshots, folders |
| `set_instance_icon`, `clear_instance_icon` | Any image as the instance picture (stored as a Prism icon) |
| `get/save_instance_settings`, `get/save_global_settings`, `change_instance_version` | Memory, Java arguments, window size, version & loader |
| `server_versions`, `create_local_server`, `list_local_servers`, `update_local_server`, `reinstall_local_server`, `delete_local_server` | Servers on this PC; console lines arrive on `local-server`, state on `local-server-state` |
| `start_local_server`, `stop_local_server`, `local_server_command`, `local_server_log`, `local_server_stats`, `lan_address` | Run, stop and talk to a local server |
| `install_server_plugin`, `list_server_plugins`, `remove_server_plugin`, `toggle_server_plugin`, `panel_install_file` | Plugins on this PC / upload a file to a panel server |
| `get_proxy_config`, `save_proxy_config` | Velocity `velocity.toml` / BungeeCord `config.yml` |
| `get_server_properties`, `save_server_properties`, `get_server_icon`, `set_server_icon`, `copy_mods_to_server`, `open_local_server_folder` | Local server settings and files (properties are raw text) |
| `server_players`, `server_player_action` | Local server players: online, whitelist, ops, bans; whitelist/op/ban/kick |
| `list_server_backups`, `create_server_backup`, `restore_server_backup`, `delete_server_backup` | Local server backups |
| `panel_write_file`, `panel_read_file_base64`, `panel_set_icon` | `server.properties` and `server-icon.png` on a panel server (only those two files) |
| `app_update_status`, `check_app_update`, `install_app_update`, `set_auto_update`, `ack_app_update` | Launcher self-update; status changes arrive on `app-update` |
| `install_content`, `install_modpack` | Planet Nation downloads; progress arrives on `download-progress` |

## Browser preview

`npm run dev` runs the UI in a normal browser. `lib/mock.ts` stands in for the Rust core, while the Planet Nation public APIs are still called for real. This is handy for UI work without building the native app.
