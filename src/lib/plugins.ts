// Server plugins (Paper, Purpur, Spigot, Bukkit, Folia) from Planet Nation and Modrinth.
// Both APIs are public and keyless. Files are installed into a local server's plugins/ folder
// or uploaded to a Planet Nation panel server through the panel's signed upload link.
import { PN } from "./pn";
import { api } from "./bridge";

export type Platform = "paper" | "purpur" | "spigot" | "bukkit" | "folia" | "velocity" | "bungeecord";
export const PLATFORMS: { id: Platform; label: string }[] = [
  { id: "paper", label: "Paper" },
  { id: "purpur", label: "Purpur" },
  { id: "spigot", label: "Spigot" },
  { id: "bukkit", label: "Bukkit" },
  { id: "folia", label: "Folia" },
  { id: "velocity", label: "Velocity" },
  { id: "bungeecord", label: "BungeeCord" },
];
/** Which plugin types each server software can load. */
export const RUNS: Record<Platform, string[]> = {
  purpur: ["purpur", "paper", "spigot", "bukkit"],
  paper: ["paper", "spigot", "bukkit"],
  spigot: ["spigot", "bukkit"],
  bukkit: ["bukkit"],
  folia: ["folia"],
  velocity: ["velocity"],
  bungeecord: ["bungeecord", "waterfall"],
};

export type PluginSource = "planetnation" | "modrinth";
export interface PluginHit {
  source: PluginSource;
  id: string;
  title: string;
  author?: string;
  description?: string;
  icon?: string | null;
  downloads?: number;
  platforms: string[];
  versions: string[];
  page_url: string;
  download_url?: string | null;
}
export interface PluginFile { title: string; url: string; filename: string; version?: string }

const MR = "https://api.modrinth.com/v2";
const enc = (v: unknown) => encodeURIComponent(JSON.stringify(v));

async function json<T>(url: string): Promise<T> {
  const r = await fetch(url, { headers: { Accept: "application/json" } });
  if (!r.ok) throw new Error(`${new URL(url).host} returned HTTP ${r.status}`);
  return r.json();
}

export async function searchPlugins(source: PluginSource, q: string, platform: Platform, mc: string, offset = 0): Promise<{ hits: PluginHit[]; total: number }> {
  const runs = RUNS[platform];
  if (source === "planetnation") {
    const p = new URLSearchParams({ limit: "50", offset: String(offset) });
    if (q) p.set("q", q);
    if (mc) p.set("version", mc);
    const r = await json<any>(`${PN}/api/plugins?${p}`);
    const hits: PluginHit[] = (r.plugins ?? [])
      .filter((x: any) => !x.platforms?.length || x.platforms.some((pl: string) => runs.includes(pl)))
      .map((x: any) => ({
        source: "planetnation", id: x.id, title: x.title, author: x.author, description: x.short_description,
        icon: x.icon_url, downloads: x.download_count, platforms: x.platforms ?? [], versions: x.game_versions ?? [],
        page_url: x.page_url, download_url: x.download_url,
      }));
    return { hits, total: r.total ?? hits.length };
  }
  const facets: string[][] = [["project_type:plugin"], runs.map((l) => `categories:${l}`)];
  if (mc) facets.push([`versions:${mc}`]);
  const p = new URLSearchParams({ limit: "20", offset: String(offset), index: q ? "relevance" : "downloads", facets: JSON.stringify(facets) });
  if (q) p.set("query", q);
  const r = await json<any>(`${MR}/search?${p}`);
  return {
    total: r.total_hits,
    hits: r.hits.map((h: any) => ({
      source: "modrinth", id: h.project_id, title: h.title, author: h.author, description: h.description, icon: h.icon_url,
      downloads: h.downloads, platforms: (h.categories ?? []).filter((c: string) => ["paper", "purpur", "spigot", "bukkit", "folia", "velocity", "bungeecord", "waterfall"].includes(c)),
      versions: h.versions ?? [], page_url: `https://modrinth.com/plugin/${h.slug}`,
    })),
  };
}

async function modrinthFile(project: string, platform: Platform, mc: string): Promise<{ file: PluginFile; deps: string[] } | null> {
  const p = `loaders=${enc(RUNS[platform])}${mc ? `&game_versions=${enc([mc])}` : ""}`;
  const [proj, versions] = await Promise.all([json<any>(`${MR}/project/${project}`), json<any[]>(`${MR}/project/${project}/version?${p}`)]);
  const v = versions.find((x) => x.version_type === "release") ?? versions[0];
  if (!v) return null;
  const f = v.files.find((x: any) => x.primary) ?? v.files[0];
  return {
    file: { title: proj.title, url: f.url, filename: f.filename, version: v.version_number },
    deps: (v.dependencies ?? []).filter((d: any) => d.dependency_type === "required" && d.project_id).map((d: any) => d.project_id),
  };
}

/** The file(s) to install for a plugin: Modrinth adds required dependencies the server doesn't already have. */
export async function resolvePlugin(hit: PluginHit, platform: Platform, mc: string, installed: string[] = []): Promise<{ files: PluginFile[]; missing: string[] }> {
  if (hit.source === "planetnation") {
    if (!hit.download_url) throw new Error(`${hit.title} has no download.`);
    return { files: [{ title: hit.title, url: hit.download_url, filename: `${hit.title.replace(/[^\w.-]+/g, "-")}.jar` }], missing: [] };
  }
  const have = installed.map((f) => f.toLowerCase());
  const files: PluginFile[] = [];
  const missing: string[] = [];
  const seen = new Set<string>();
  const queue = [hit.id];
  while (queue.length && seen.size < 20) {
    const id = queue.shift()!;
    if (seen.has(id)) continue;
    seen.add(id);
    const r = await modrinthFile(id, platform, mc);
    if (!r) {
      if (id === hit.id) throw new Error(`${hit.title} has no ${platform} build for Minecraft ${mc}.`);
      const proj = await json<any>(`${MR}/project/${id}`).catch(() => ({ title: id }));
      missing.push(proj.title);
      continue;
    }
    // Skip dependencies that look installed already (same jar name prefix).
    const stem = r.file.filename.toLowerCase().replace(/[-_ ]?v?\d.*$/, "");
    if (id !== hit.id && stem && have.some((h) => h.startsWith(stem))) continue;
    files.push(r.file);
    queue.push(...r.deps);
  }
  return { files, missing };
}

/** Where plugins go: a server on this PC, or a Planet Nation panel server. */
export type PluginTarget =
  | { kind: "local"; id: string; name: string }
  | { kind: "panel"; id: string; name: string };

export async function installPluginFile(t: PluginTarget, f: PluginFile) {
  return t.kind === "local" ? api.installServerPlugin(t.id, f.url, f.filename) : api.panelInstallFile(t.id, "/plugins", f.url, f.filename);
}

/** Panel call that silently signs in again through Planet Nation SSO if the panel session ended. */
export async function panelCall<T = any>(method: string, path: string, body?: unknown): Promise<T> {
  try {
    return await api.panel<T>(method, path, body);
  } catch (e) {
    if (!String(e).includes("Not connected to the game panel")) throw e;
    await api.panelConnect();
    return api.panel<T>(method, path, body);
  }
}

export interface InstalledPlugin { file: string; size: number; enabled: boolean }

export async function listInstalled(t: PluginTarget): Promise<InstalledPlugin[]> {
  if (t.kind === "local") return api.serverPlugins(t.id);
  const r = await panelCall<{ data: { attributes: { name: string; is_file: boolean; size: number } }[] }>("GET", `/api/client/servers/${t.id}/files/list?directory=${encodeURIComponent("/plugins")}`).catch((e) => {
    if (/not found|404/i.test(String(e))) return { data: [] };
    throw e;
  });
  return r.data
    .map((d) => d.attributes)
    .filter((a) => a.is_file && /\.jar(\.disabled)?$/i.test(a.name))
    .map((a) => ({ file: a.name, size: a.size, enabled: a.name.toLowerCase().endsWith(".jar") }))
    .sort((a, b) => a.file.localeCompare(b.file));
}

export async function removeInstalled(t: PluginTarget, file: string) {
  if (t.kind === "local") return api.removeServerPlugin(t.id, file);
  await panelCall("POST", `/api/client/servers/${t.id}/files/delete`, { root: "/plugins", files: [file] });
}

export async function toggleInstalled(t: PluginTarget, file: string, enabled: boolean) {
  if (t.kind === "local") return api.toggleServerPlugin(t.id, file, enabled);
  const base = file.replace(/\.disabled$/i, "");
  const to = enabled ? base : `${base}.disabled`;
  await panelCall("PUT", `/api/client/servers/${t.id}/files/rename`, { root: "/plugins", files: [{ from: file, to }] });
  return to;
}

/** Best guess of a panel server's software and Minecraft version (egg name + startup variables). */
export async function detectPanelServer(id: string): Promise<{ platform: Platform | null; mc: string }> {
  const [srv, startup] = await Promise.all([
    panelCall<any>("GET", `/api/client/servers/${id}?include=egg`).catch(() => null),
    panelCall<any>("GET", `/api/client/servers/${id}/startup`).catch(() => null),
  ]);
  const egg = String(srv?.attributes?.relationships?.egg?.attributes?.name ?? "").toLowerCase();
  const platform = egg.includes("waterfall") ? "bungeecord" : (["velocity", "bungeecord", "purpur", "folia", "paper", "spigot", "bukkit"] as Platform[]).find((p) => egg.includes(p)) ?? null;
  let mc = "";
  for (const v of startup?.data ?? []) {
    const a = v.attributes ?? {};
    if (/^(MINECRAFT_VERSION|MC_VERSION|VERSION)$/i.test(a.env_variable ?? "")) {
      const val = String(a.server_value || a.default_value || "");
      if (/^\d+\.\d+/.test(val)) mc = val;
    }
  }
  return { platform, mc };
}
