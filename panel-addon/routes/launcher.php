<?php

use Illuminate\Support\Facades\Route;
use Pterodactyl\Http\Controllers\Launcher\CurseForgeController;

/*
|--------------------------------------------------------------------------
| PN Launcher routes
|--------------------------------------------------------------------------
|
| Endpoint: /api/launcher
| Auth: a Planet Nation login access token (PlanetNationBearer). Stateless, read-only.
|
*/

Route::prefix('/curseforge')->group(function () {
    Route::get('/search', [CurseForgeController::class, 'search']);
    Route::get('/mod/{mod}', [CurseForgeController::class, 'show'])->where('mod', '[0-9]+');
    Route::get('/mod/{mod}/files', [CurseForgeController::class, 'files'])->where('mod', '[0-9]+');
    Route::get('/mod/{mod}/files/{file}/download', [CurseForgeController::class, 'download'])->where(['mod' => '[0-9]+', 'file' => '[0-9]+']);
});
