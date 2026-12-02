# Planet Nation APIs used by the launcher

All of these are public and read-only, with no API key. The launcher keeps requests modest: lists load 24 at a time, and panel stats refresh every 15 seconds only while the Hosting page is open.

| Area | Endpoint | Used for |
|---|---|---|
| Server list | `GET /api/serverlist?q&mode&version&edition&sort&limit&offset` | Servers page, Home "Popular servers" |
| | `GET /api/serverlist/{id}` | Join dialog (full description) |
| Modpacks | `GET /api/modpacks?q&loader&version` · `/{id}` | Browse → Modpacks, server "Install & join" |
| Mods | `GET /api/mods?q&loader&version` · `/{id}` | Browse → Mods |
| Shaders | `GET /api/shaders?q&loader&version` · `/{id}` | Browse → Shaders |
| Resource packs | `GET /api/resourcepacks?q&resolution&category&version` · `/{id}` | Browse → Resource Packs |
| Server jars | `GET /api/jars/vanilla?channel=release&limit=1` | Latest release for "What's new" |
| Changelogs | `GET /mcjars/changelog?version=` | Patch notes on Home (sanitised again client-side) |
| Skins | `GET /api/skin/avatar/{style}/{player}.png` | Player render and heads |
| Add your server | `https://planetnation.org/serverlist/submit?name&edition&versions&address&port` | "Add your server" and "List on Planet Nation" (from Hosting, prefilled) |

## Login (OIDC)

Discovery: `https://planetnation.org/.well-known/openid-configuration`. See [SECURITY.md](SECURITY.md) for the flow.

## Game panel (Pterodactyl client API, via SSO session)

| Endpoint | Used for |
|---|---|
| `GET /api/client/account` | Confirm the session |
| `GET /api/client?include=allocations` | Server list and addresses |
| `GET /api/client/servers/{id}/resources` | CPU / RAM / disk / uptime |
| `POST /api/client/servers/{id}/power` `{signal}` | start / stop / restart / kill |
| `GET /api/client/servers/{id}/websocket` | Console token (Wings websocket) |
| `GET /api/client/servers/{id}/files/list?directory=` | File browser |
| `GET /api/client/servers/{id}/files/download?file=` | Signed download URL |
| `GET/POST /api/client/servers/{id}/backups` | List / create backups |
| `GET /api/client/servers/{id}/backups/{uuid}/download` | Signed backup URL |
