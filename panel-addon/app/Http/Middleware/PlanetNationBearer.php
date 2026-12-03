<?php

namespace Pterodactyl\Http\Middleware;

use Closure;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Http;
use Illuminate\Support\Facades\Cache;
use Symfony\Component\HttpFoundation\Response;

/**
 * Accepts a request only when it carries a valid Planet Nation login access token
 * ("Authorization: Bearer …" from PN Launcher). The token is checked against Planet Nation's
 * /oauth/userinfo endpoint; a successful check is cached for a few minutes under a hash of the
 * token (the token itself is never stored or logged).
 */
class PlanetNationBearer
{
    public function handle(Request $request, Closure $next): Response
    {
        $token = (string) $request->bearerToken();
        if ($token === '' || strlen($token) > 4096) {
            return response()->json(['error' => 'Sign in with Planet Nation to use this.'], 401);
        }

        $key = 'pn-launcher-token:' . hash('sha256', $token);
        $sub = Cache::get($key);
        if (!$sub) {
            $issuer = rtrim((string) config('services.planetnation.issuer', 'https://planetnation.org'), '/');
            try {
                $res = Http::withToken($token)->acceptJson()->timeout(8)->get($issuer . '/oauth/userinfo');
            } catch (\Throwable) {
                return response()->json(['error' => 'Planet Nation sign-in could not be checked. Try again.'], 503);
            }
            $sub = $res->ok() ? (string) ($res->json('sub') ?? '') : '';
            if ($sub === '') {
                return response()->json(['error' => 'Your Planet Nation sign-in has expired. Sign in again.'], 401);
            }
            Cache::put($key, $sub, now()->addMinutes(5));
        }

        $request->attributes->set('planetnation_sub', $sub);

        return $next($request);
    }
}
