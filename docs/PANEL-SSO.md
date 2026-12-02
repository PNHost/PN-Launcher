# Planet Nation sign-in on the game panel

The launcher's **Hosting** page connects through the panel's own Planet Nation sign-in at `/auth/planetnation`. It never stores a panel API key, so the panel has to have this sign-in installed.

> **Planet Nation's panel** (`https://client.planetnation.org`) already has it installed and configured in **Admin → Settings → Login**. The rest of this page is for other panels, or for troubleshooting.

## Check whether it's installed

```bash
curl -sI https://client.planetnation.org/auth/planetnation | grep -iE "^HTTP|^location"
```

| Result | Meaning |
|---|---|
| `HTTP/2 302` + `location: https://planetnation.org/oauth/authorize?...` | ✅ Installed. The launcher will work. |
| `HTTP/2 200` (no location) | ❌ Not installed, or the route is shadowed. The panel is serving its normal page. |

## Install it

Follow **"Adding it to a Pterodactyl panel"** in the Planet Nation Login docs (steps 1–8):

1. Register the panel as a login app: type **Website with a server**, **Trusted**, return address `https://client.planetnation.org/auth/planetnation/callback`.
2. Add `PLANETNATION_*` to the panel's `.env`, and the `planetnation` block to `config/services.php`.
3. Run the migration that adds `users.planetnation_id`.
4. Add `app/Http/Controllers/Auth/PlanetNationController.php`.
5. Add the two routes to `routes/auth.php`.
6. *(Optional)* Add the button to `LoginContainer.tsx`. The launcher doesn't need it.
7. Deploy: `php artisan migrate --force`, `yarn build:production`, `php artisan optimize:clear`.

### Common pitfalls

- **Route order.** If `routes/auth.php` (or a theme or addon) ends with a catch-all such as `Route::get('/{react}', …)->where('react', '.+')`, the Planet Nation routes must come **before** it. Otherwise the catch-all answers first and you get the `200` above.
- **Route cache.** After editing routes, run `php artisan optimize:clear` (or `route:clear`). A cached route list ignores new routes.
- **Custom panel themes** sometimes ship their own `routes/auth.php` and overwrite yours when updated.

When the `curl` check shows a `302`, open the launcher and click **Hosting → Connect with Planet Nation**.
