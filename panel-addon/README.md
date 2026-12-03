# PN Launcher panel add-on

Adds a read-only **CurseForge relay** to the Planet Nation game panel at `/api/launcher/curseforge/*`. CurseForge's API needs a secret key, so the launcher can't call it directly without shipping that key. The panel already has a key configured for its own CurseForge features. This add-on reuses it. Only callers with a valid **Planet Nation login access token** get an answer.

| Endpoint | Purpose |
|---|---|
| `GET /api/launcher/curseforge/search?kind=&q=&version=&loader=&sort=&offset=&limit=` | Search mods, modpacks, resource packs, shaders, maps (worlds) or datapacks |
| `GET /api/launcher/curseforge/mod/{id}` | Project details + sanitised description |
| `GET /api/launcher/curseforge/mod/{id}/files?version=&loader=` | Files, with required dependencies |
| `GET /api/launcher/curseforge/mod/{id}/files/{file}/download` | Download URL, or `page_url` if the author blocks third-party downloads |

## Files

```
app/Http/Middleware/PlanetNationBearer.php            new
app/Http/Controllers/Launcher/CurseForgeController.php new
routes/launcher.php                                   new
app/Providers/RouteServiceProvider.php                + 4 lines (see below)
```

Add this inside `$this->routes(function () { … })`, after the `/api/remote` block:

```php
Route::middleware(['throttle:120,1', \Pterodactyl\Http\Middleware\PlanetNationBearer::class])
    ->prefix('/api/launcher')
    ->group(base_path('routes/launcher.php'));
```

Then run `php artisan optimize:clear`. No migration and no front-end rebuild are needed.

## Test

```bash
curl -s https://client.planetnation.org/api/launcher/curseforge/search?kind=mods   # → 401 without a token
```
