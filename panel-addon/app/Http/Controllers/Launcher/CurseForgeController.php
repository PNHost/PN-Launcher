<?php

namespace Pterodactyl\Http\Controllers\Launcher;

use Illuminate\Http\Request;
use Illuminate\Http\JsonResponse;
use Pterodactyl\Exceptions\DisplayException;
use Pterodactyl\Http\Controllers\Controller;
use Pterodactyl\Services\Maps\HtmlSanitizer;
use Pterodactyl\Services\Plugins\CurseForgeClient;

/**
 * Read-only CurseForge relay for PN Launcher. The CurseForge API key stays on the panel
 * (config('curseforge.api_key')); callers are Planet Nation users (see PlanetNationBearer).
 */
class CurseForgeController extends Controller
{
    /** Launcher content kinds → CurseForge class IDs (Minecraft). */
    private const CLASSES = [
        'mods' => CurseForgeClient::CLASS_MODS,
        'modpacks' => CurseForgeClient::CLASS_MODPACKS,
        'resourcepacks' => CurseForgeClient::CLASS_RESOURCE_PACKS,
        'shaders' => 6552,
        'maps' => CurseForgeClient::CLASS_WORLDS,
        'datapacks' => CurseForgeClient::CLASS_DATAPACKS,
    ];

    public function __construct(private CurseForgeClient $client)
    {
    }

    public function search(Request $request): JsonResponse
    {
        $data = $request->validate([
            'kind' => 'required|in:mods,modpacks,resourcepacks,shaders,maps,datapacks',
            'q' => 'nullable|string|max:100',
            'version' => 'nullable|string|max:32',
            'loader' => 'nullable|string|in:forge,fabric,quilt,neoforge',
            'sort' => 'nullable|string|in:relevance,downloads,follows,newest,updated',
            'offset' => 'nullable|integer|min:0|max:9950',
            'limit' => 'nullable|integer|min:1|max:50',
        ]);

        return $this->guard(function () use ($data) {
            $loader = !empty($data['loader']) ? CurseForgeClient::loaderNameToType($data['loader']) : null;
            $r = $this->client->search(
                (string) ($data['q'] ?? ''),
                self::CLASSES[$data['kind']],
                [],
                $data['version'] ?? null,
                $loader,
                (int) ($data['limit'] ?? 24),
                (int) ($data['offset'] ?? 0),
                $data['sort'] ?? (empty($data['q']) ? 'downloads' : 'relevance'),
            );

            return ['total' => min((int) $r['total'], 10000), 'hits' => array_map(fn (array $m) => $this->project($m), $r['hits'])];
        });
    }

    public function show(int $mod): JsonResponse
    {
        return $this->guard(function () use ($mod) {
            $out = $this->project($this->client->getMod($mod));
            $out['description_html'] = HtmlSanitizer::clean($this->client->getModDescription($mod));

            return $out;
        });
    }

    private function project(array $mod): array
    {
        $versions = [];
        $loaders = [];
        foreach ($mod['latestFilesIndexes'] ?? [] as $i) {
            $versions[$i['gameVersion']] = true;
            if (isset($i['modLoader']) && ($name = CurseForgeClient::loaderTypeToName((int) $i['modLoader']))) {
                $loaders[strtolower($name)] = true;
            }
        }

        return [
            'id' => $mod['id'],
            'title' => $mod['name'] ?? '',
            'slug' => $mod['slug'] ?? (string) $mod['id'],
            'author' => $mod['authors'][0]['name'] ?? null,
            'short_description' => $mod['summary'] ?? '',
            'icon_url' => $mod['logo']['thumbnailUrl'] ?? null,
            'page_url' => $mod['links']['websiteUrl'] ?? null,
            'download_count' => (int) ($mod['downloadCount'] ?? 0),
            'game_versions' => array_values(array_filter(array_keys($versions), fn ($v) => preg_match('/^\d/', $v))),
            'loaders' => array_keys($loaders),
            'categories' => array_map(fn ($c) => $c['name'], $mod['categories'] ?? []),
            'gallery' => array_map(fn ($s) => $s['url'], $mod['screenshots'] ?? []),
            'allow_distribution' => $mod['allowModDistribution'] ?? true,
            'updated_at' => $mod['dateModified'] ?? null,
        ];
    }

    public function files(Request $request, int $mod): JsonResponse
    {
        $data = $request->validate([
            'version' => 'nullable|string|max:32',
            'loader' => 'nullable|string|in:forge,fabric,quilt,neoforge',
        ]);

        return $this->guard(function () use ($mod, $data) {
            $loader = !empty($data['loader']) ? CurseForgeClient::loaderNameToType($data['loader']) : null;
            $files = $this->client->getModFiles($mod, $data['version'] ?? null, $loader);

            return ['files' => array_map(fn ($f) => [
                'id' => $f['id'],
                'name' => $f['displayName'] ?? $f['fileName'] ?? '',
                'file_name' => $f['fileName'] ?? '',
                'release_type' => [1 => 'release', 2 => 'beta', 3 => 'alpha'][$f['releaseType'] ?? 1] ?? 'release',
                'game_versions' => $f['gameVersions'] ?? [],
                'date' => $f['fileDate'] ?? null,
                'size' => $f['fileLength'] ?? null,
                'download_url' => $f['downloadUrl'] ?? null,
                // relationType 3 = required dependency
                'dependencies' => array_values(array_map(fn ($d) => $d['modId'], array_filter($f['dependencies'] ?? [], fn ($d) => ($d['relationType'] ?? 0) === 3))),
                // relationType 5 = incompatible
                'incompatible' => array_values(array_map(fn ($d) => $d['modId'], array_filter($f['dependencies'] ?? [], fn ($d) => ($d['relationType'] ?? 0) === 5))),
            ], $files)];
        });
    }

    public function download(int $mod, int $file): JsonResponse
    {
        return $this->guard(function () use ($mod, $file) {
            $url = $this->client->getModFileDownloadUrl($mod, $file);
            if (!$url) {
                // The author doesn't allow third-party downloads - send the player to the page instead.
                $page = $this->client->getMod($mod)['links']['websiteUrl'] ?? null;

                return ['url' => null, 'page_url' => $page];
            }

            return ['url' => $url];
        });
    }

    private function guard(callable $fn): JsonResponse
    {
        if (!CurseForgeClient::isConfigured()) {
            return response()->json(['error' => 'CurseForge is turned off on Planet Nation right now.'], 503);
        }
        try {
            return response()->json($fn());
        } catch (DisplayException $e) {
            return response()->json(['error' => $e->getMessage()], 502);
        }
    }
}
