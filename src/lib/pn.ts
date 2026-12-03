// Planet Nation public APIs (read-only, no key, CORS open).
export const PN = "https://planetnation.org";

export type ContentKind = "modpacks" | "mods" | "shaders" | "resourcepacks" | "maps" | "schematics" | "datapacks";

const LIST_KEY: Record<ContentKind | "serverlist", string> = {
  modpacks: "modpacks",
  mods: "mods",
  shaders: "shaders",
  resourcepacks: "resource_packs",
  maps: "maps",
  schematics: "schematics",
  datapacks: "datapacks",
  serverlist: "servers",
};
const ONE_KEY: Record<ContentKind | "serverlist", string> = {
  modpacks: "modpack",
  mods: "mod",
  shaders: "shader",
  resourcepacks: "resource_pack",
  maps: "map",
  schematics: "schematic",
  datapacks: "datapack",
  serverlist: "server",
};

export interface ContentItem {
  id: string;
  title: string;
  author?: string;
  short_description?: string;
  description?: string;
  icon_url?: string | null;
  download_url?: string | null;
  page_url?: string;
  game_versions?: string[];
  loaders?: string[];
  categories?: string[];
  resolution?: string;
  tags?: string[];
  gallery?: string[];
  download_count?: number;
  view_count?: number;
  size_bytes?: number;
  /** Schematics: file format, dimensions, block count and the direct file link. */
  format?: "schem" | "litematic" | "schematic" | "nbt";
  size?: { x: number; y: number; z: number };
  block_count?: number;
  direct_url?: string;
  /** Maps: optional resource pack that goes with the map. */
  resource_pack_url?: string | null;
  editions?: string[];
  created_at?: string;
}

export interface Server {
  id: string;
  name: string;
  ip_address: string;
  port: number;
  edition: "java" | "bedrock";
  address: string;
  short_description?: string;
  description?: string;
  software?: string;
  game_modes?: string[];
  versions?: string[];
  tags?: string[];
  country?: string;
  website_url?: string | null;
  discord_url?: string | null;
  icon_url?: string | null;
  banner_url?: string | null;
  is_online: boolean;
  player_count: number | null;
  max_players: number | null;
  motd?: string;
  live_favicon?: string | null;
  vote_count: number;
  rating: number | null;
  review_count?: number;
  page_url: string;
}

export interface Page<T> {
  total: number;
  limit: number;
  offset: number;
  items: T[];
}

function qs(params: Record<string, string | number | undefined | null>) {
  const u = new URLSearchParams();
  for (const [k, v] of Object.entries(params)) if (v !== undefined && v !== null && v !== "") u.set(k, String(v));
  const s = u.toString();
  return s ? "?" + s : "";
}

async function getJson<T>(path: string): Promise<T> {
  const r = await fetch(PN + path, { headers: { Accept: "application/json" } });
  const body = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(body?.error || `Planet Nation returned HTTP ${r.status}`);
  return body as T;
}

export async function listContent(kind: ContentKind, params: Record<string, string | number | undefined>) {
  const res = await getJson<any>(`/api/${kind}${qs(params)}`);
  return { total: res.total, limit: res.limit, offset: res.offset, items: res[LIST_KEY[kind]] ?? [] } as Page<ContentItem>;
}

export async function getContent(kind: ContentKind, id: string) {
  const res = await getJson<any>(`/api/${kind}/${encodeURIComponent(id)}`);
  return res[ONE_KEY[kind]] as ContentItem;
}

export async function listServers(params: Record<string, string | number | undefined>) {
  const res = await getJson<any>(`/api/serverlist${qs(params)}`);
  return { total: res.total, limit: res.limit, offset: res.offset, items: res.servers ?? [] } as Page<Server>;
}

export async function getServer(id: string) {
  const res = await getJson<any>(`/api/serverlist/${encodeURIComponent(id)}`);
  return res.server as Server;
}

export async function latestRelease() {
  const jars = await getJson<any>(`/api/jars/vanilla?channel=release&limit=1`);
  const v = jars.versions?.[0]?.version as string | undefined;
  if (!v) return null;
  const notes = await getJson<any>(`/mcjars/changelog?version=${encodeURIComponent(v)}`);
  return notes as { version: string; found: boolean; title?: string; image?: string | null; body?: string; wiki: string; date?: string };
}

export const avatar = (player: string, style = "head3d", size = 128) =>
  `${PN}/api/skin/avatar/${style}/${encodeURIComponent(player)}.png?size=${size}`;

/** Prefilled "Add your server" link (see Planet Nation docs). */
export function submitServerLink(p: { name?: string; edition?: string; versions?: string[]; address?: string; port?: number }) {
  return `${PN}/serverlist/submit${qs({
    name: p.name,
    edition: p.edition,
    versions: p.versions?.join(","),
    address: p.address,
    port: p.port,
  })}`;
}

export const LOADERS: Record<ContentKind, string[]> = {
  modpacks: ["forge", "fabric", "quilt", "neoforge"],
  mods: ["forge", "fabric", "quilt", "neoforge", "babric", "javaagent"],
  shaders: ["iris", "optifine", "oculus", "canvas", "vanilla"],
  resourcepacks: [],
  maps: [],
  schematics: [],
  datapacks: [],
};

export const RP_CATEGORIES = ["vanilla-plus", "faithful", "realistic", "cartoon", "medieval", "modern", "fantasy", "simplistic", "pvp", "utility", "gui", "font", "audio", "animated", "models", "themed"];
export const RP_RESOLUTIONS = ["8x", "16x", "32x", "64x", "128x", "256x", "512x"];
export const GAME_MODES = ["Survival", "Skyblock", "PvP", "Creative", "Factions", "Prison", "Minigames", "SMP", "Towny", "Roleplay", "Anarchy", "Modded"];
