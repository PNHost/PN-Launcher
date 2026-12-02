# Planet Nation setup

## 1. Register the launcher as a login app

In **Planet Nation → Admin dashboard → Login Apps → Add a login app**:

| Field | Value |
|---|---|
| App name | `PN Launcher` (shown as "Sign in to PN Launcher") |
| Homepage | `https://planetnation.org` (or the launcher's download page) |
| Sign-in return address | `org.planetnation.launcher:/callback` |
| Sign-out return address | *(leave empty)* |
| Type | **Browser or mobile app** (public client, no secret, PKCE required) |
| Trusted | **Yes**. It's Planet Nation's own app, so it skips the "Allow" screen. |

You get a **client ID** (`pn_…`). Client IDs are public by design and safe to commit. **No client secret** is issued for this app type, and the launcher must never have one.

## 2. Put the client ID in the build

Either edit the default in `src-tauri/src/config.rs`:

```rust
None => "pn_REPLACE_WITH_LAUNCHER_CLIENT_ID",
```

or set it at build time (as CI does from a repository **variable**, not a secret):

```bash
PN_CLIENT_ID=pn_xxxxxxxx npm run tauri build
```

Optional build-time overrides: `PN_ISSUER` (default `https://planetnation.org`) and `PN_PANEL_URL` (default `https://panel.planetnation.org`).

## 3. Game panel

No changes are needed. The panel already supports Planet Nation SSO at `/auth/planetnation` (see "Adding it to a Pterodactyl panel" in the Login docs). The launcher opens that route in a hidden window, and the panel signs the user in.

Requirements on the panel side, all part of the standard SSO setup:

- The `users.planetnation_id` column, and the `PlanetNationController` routes.
- The panel login app marked **Trusted**, so there is no consent screen to click through.
- Accounts with panel 2FA are refused by design. Those users manage their server in the panel website.

## 4. Test

1. `npm run tauri dev`
2. Click **Log in with Planet Nation**, sign in, and you land on Home.
3. Go to **Hosting → Connect with Planet Nation**. Your servers appear without a second sign-in.
4. In **Settings → Minecraft accounts → Add / manage accounts**, add a Microsoft account in Prism, then press **Play**.
