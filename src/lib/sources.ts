// Content sources: Planet Nation, Modrinth and CurseForge behind one interface — modelled on how
// Prism Launcher installs content: per-instance filtering, a version per project, required
// dependencies resolved automatically, and packwiz/Prism metadata written for updates.
//  - Planet Nation: public API (no key).
//  - Modrinth: public API (no key), https://docs.modrinth.com
//  - CurseForge: needs an API key, so it goes through Planet Nation's relay on the panel, which
//    only answers callers signed in with Planet Nation (see panel-addon/).
import { api, type Instance } from "./bridge";
import { listContent, getContent, type ContentItem, type ContentKind, type Page } from "./pn";

export type SourceId = "planetnation" | "modrinth" | "curseforge";

export interface Item extends ContentItem {
  source: SourceId;
  slug?: string;
  description_html?: string;
  allow_distribution?: boolean;
}

export interface Version {
  id: string;
  /** Schematic file format, when the version is a schematic. */
  format?: string;
  name: string;
  number?: string;
  game_versions: string[];
  loaders: string[];
  type: "release" | "beta" | "alpha";
  date?: string;
  url: string | null;
  filename?: string;
  size?: number;
  /** Required dependency project ids. */
  deps: string[];
  /** Project ids this file says it can't run with. */
  incompatible?: string[];
  /** Exact dependency builds the author pinned (Modrinth): project id → version id. */
  depVersions?: Record<string, string>;
}

export interface ContentMeta {
  provider: "modrinth" | "curseforge";
  slug: string;
  name: string;
  project_id: string;
  version_id: string;
  version_number?: string;
  release_type?: string;
  loaders: string[];
  mc_versions: string[];
  replaces?: string;
}

export interface PlanEntry {
  item: Item;
  version: Version;
  url: string;
  meta: ContentMeta | null;
  /** Pulled in as a required dependency of another entry. */
  dependency: boolean;
  /** Names of installed or selected mods this entry says it's incompatible with. */
  conflicts?: string[];
}

export interface SearchParams {
  q?: string;
  version?: string;
  loader?: string;
  sort?: string;
  offset: number;
  limit: number;
}

export interface Source {
  id: SourceId;
  label: string;
  /** Content kinds this source offers. */
  kinds: ContentKind[];
  loaders: Record<ContentKind, string[]>;
  sorts: { id: string; label: string }[];
  search(kind: ContentKind, p: SearchParams): Promise<Page<Item>>;
  details(kind: ContentKind, it: Item): Promise<Item>;
  /** Versions/files of a project, newest first, optionally filtered to an instance. */
  versions(kind: ContentKind, it: Item, inst: Instance | null): Promise<Version[]>;
  /** Fetch a project by id (used for dependencies). */
  project(id: string): Promise<Item>;
  /** Final download URL for a version (CurseForge may need an extra lookup). */
  url(it: Item, v: Version): Promise<string>;
}

const LOADERS_MC = ["fabric", "quilt", "forge", "neoforge"];
const RELEASE = /^\d+(\.\d+)+$/;

/** Newest full releases first (e.g. 1.21.4), then snapshots and others. */
function sortVersions(v: string[]) {
  const r = [...v].reverse();
  return [...r.filter((x) => RELEASE.test(x)), ...r.filter((x) => !RELEASE.test(x))];
}

/** Best version for an instance: newest release, else newest anything. */
export function bestVersion(vs: Version[]) {
  return vs.find((v) => v.type === "release") ?? vs[0] ?? null;
}

const usesLoader = (kind: ContentKind) => kind === "mods" || kind === "modpacks";
const NO_LOADERS: Record<"maps" | "schematics" | "datapacks", string[]> = { maps: [], schematics: [], datapacks: [] };
const ALL_KINDS: ContentKind[] = ["modpacks", "mods", "shaders", "resourcepacks", "maps", "schematics", "datapacks"];

// ---------------- Planet Nation ----------------
const planetnation: Source = {
  id: "planetnation",
  label: "Planet Nation",
  kinds: ALL_KINDS,
  loaders: {
    modpacks: ["forge", "fabric", "quilt", "neoforge"],
    mods: ["forge", "fabric", "quilt", "neoforge", "babric", "javaagent"],
    shaders: ["iris", "optifine", "oculus", "canvas", "vanilla"],
    resourcepacks: [],
    ...NO_LOADERS,
  },
  sorts: [],
  async search(kind, p) {
    const r = await listContent(kind, { q: p.q, version: p.version, loader: kind !== "resourcepacks" ? p.loader : undefined, limit: p.limit, offset: p.offset });
    return { ...r, items: r.items.map((i) => ({ ...i, source: "planetnation" as const })) };
  },
  async details(kind, it) {
    return { ...it, ...(await getContent(kind, it.id)), source: "planetnation" };
  },
  async versions(_kind, it) {
    // Planet Nation listings have a single current file.
    // Schematics: the direct link keeps the real file extension (.schem / .litematic / …).
    const url = it.direct_url ?? it.download_url ?? null;
    return [{ id: it.id, name: it.title, game_versions: it.game_versions ?? [], loaders: it.loaders ?? [], type: "release", url, deps: [], format: it.format }];
  },
  async project() {
    throw new Error("Not supported");
  },
  async url(it, v) {
    if (!v.url) throw new Error(`EXTERNAL_PAGE:${it.page_url ?? ""}`);
    return v.url;
  },
};

// ---------------- Modrinth ----------------
const MR = "https://api.modrinth.com/v2";
const MR_TYPE: Record<ContentKind, string> = { modpacks: "modpack", mods: "mod", shaders: "shader", resourcepacks: "resourcepack", datapacks: "datapack", maps: "", schematics: "" };
const MR_LOADER_CATS = new Set(["fabric", "quilt", "forge", "neoforge", "iris", "optifine", "canvas", "vanilla", "minecraft", "liteloader", "rift", "babric", "modloader", "bukkit", "paper", "datapack"]);

export async function mr<T>(path: string, init?: RequestInit): Promise<T> {
  const r = await fetch(MR + path, { ...init, headers: { Accept: "application/json", "Content-Type": "application/json", ...(init?.headers ?? {}) } });
  if (!r.ok) throw new Error(r.status === 404 ? "Not found on Modrinth." : `Modrinth returned HTTP ${r.status}`);
  return r.json();
}

function mrItem(h: any): Item {
  return {
    source: "modrinth",
    id: h.project_id ?? h.id,
    slug: h.slug,
    title: h.title,
    author: h.author,
    short_description: h.description,
    icon_url: h.icon_url || null,
    page_url: `https://modrinth.com/${h.project_type}/${h.slug}`,
    download_count: h.downloads,
    game_versions: sortVersions(h.versions ?? h.game_versions ?? []),
    loaders: (h.loaders ?? h.categories ?? []).filter((c: string) => MR_LOADER_CATS.has(c)),
    categories: (h.display_categories ?? h.categories ?? []).filter((c: string) => !MR_LOADER_CATS.has(c)),
    gallery: (h.gallery ?? []).map((g: any) => (typeof g === "string" ? g : g.url)),
  };
}

/** A Modrinth version object → our Version. */
export function mrVersion(v: any): Version {
  const f = v.files.find((x: any) => x.primary) ?? v.files[0];
  const req = (v.dependencies ?? []).filter((d: any) => d.dependency_type === "required" && d.project_id);
  return {
    id: v.id,
    name: v.name,
    number: v.version_number,
    game_versions: v.game_versions,
    loaders: v.loaders,
    type: v.version_type,
    date: v.date_published,
    url: f?.url ?? null,
    filename: f?.filename,
    size: f?.size,
    deps: req.map((d: any) => d.project_id),
    depVersions: Object.fromEntries(req.filter((d: any) => d.version_id).map((d: any) => [d.project_id, d.version_id])),
    incompatible: (v.dependencies ?? []).filter((d: any) => d.dependency_type === "incompatible" && d.project_id).map((d: any) => d.project_id),
  };
}

/** The exact dependency build a Modrinth author pinned, if it fits the instance. */
export async function pinnedVersion(versionId: string, inst: Instance, kind: ContentKind): Promise<Version | null> {
  try {
    const v = mrVersion(await mr<any>(`/version/${versionId}`));
    const mcOk = !inst.mc_version || v.game_versions.includes(inst.mc_version);
    const loaderOk = kind !== "mods" || !inst.loader || v.loaders.includes(inst.loader) || (inst.loader === "quilt" && v.loaders.includes("fabric"));
    return mcOk && loaderOk ? v : null;
  } catch {
    return null;
  }
}

const modrinth: Source = {
  id: "modrinth",
  label: "Modrinth",
  kinds: ["modpacks", "mods", "shaders", "resourcepacks", "datapacks"],
  loaders: { modpacks: LOADERS_MC, mods: LOADERS_MC, shaders: ["iris", "optifine", "canvas", "vanilla"], resourcepacks: [], ...NO_LOADERS },
  sorts: [
    { id: "relevance", label: "Relevance" },
    { id: "downloads", label: "Downloads" },
    { id: "follows", label: "Follows" },
    { id: "newest", label: "Newest" },
    { id: "updated", label: "Updated" },
  ],
  async search(kind, p) {
    const facets: string[][] = [[`project_type:${MR_TYPE[kind]}`]];
    if (p.version) facets.push([`versions:${p.version}`]);
    if (p.loader && kind !== "resourcepacks") facets.push([`categories:${p.loader}`]);
    const u = new URLSearchParams({ facets: JSON.stringify(facets), limit: String(p.limit), offset: String(p.offset), index: p.sort || (p.q ? "relevance" : "downloads") });
    if (p.q) u.set("query", p.q);
    const r = await mr<any>(`/search?${u}`);
    return { total: r.total_hits, limit: r.limit, offset: r.offset, items: r.hits.map(mrItem) };
  },
  async details(_kind, it) {
    const p = await mr<any>(`/project/${it.id}`);
    return { ...it, ...mrItem({ ...p, author: it.author }), description: p.body };
  },
  async versions(kind, it, inst) {
    const u = new URLSearchParams();
    if (inst?.mc_version) u.set("game_versions", JSON.stringify([inst.mc_version]));
    if (kind === "datapacks") u.set("loaders", JSON.stringify(["datapack"]));
    // Quilt runs Fabric mods, and most of them are only tagged "fabric".
    else if (usesLoader(kind) && inst?.loader) u.set("loaders", JSON.stringify(inst.loader === "quilt" && kind === "mods" ? ["quilt", "fabric"] : [inst.loader]));
    const vs = await mr<any[]>(`/project/${it.id}/version?${u}`);
    return vs.map(mrVersion);
  },
  async project(id) {
    return mrItem(await mr<any>(`/project/${id}`));
  },
  async url(_it, v) {
    if (!v.url) throw new Error("This version has no file.");
    return v.url;
  },
};

// ---------------- CurseForge (via Planet Nation relay) ----------------
function cfItem(h: any): Item {
  return { ...h, id: String(h.id), slug: h.slug ?? (h.page_url ? String(h.page_url).split("/").pop() : String(h.id)), source: "curseforge" };
}

const curseforge: Source = {
  id: "curseforge",
  label: "CurseForge",
  kinds: ["modpacks", "mods", "shaders", "resourcepacks", "maps", "datapacks"],
  loaders: { modpacks: LOADERS_MC, mods: LOADERS_MC, shaders: [], resourcepacks: [], ...NO_LOADERS },
  sorts: [
    { id: "relevance", label: "Featured" },
    { id: "downloads", label: "Downloads" },
    { id: "follows", label: "Popularity" },
    { id: "newest", label: "Newest" },
    { id: "updated", label: "Updated" },
  ],
  async search(kind, p) {
    const r = await api.cf<{ total: number; hits: any[] }>("search", {
      kind, q: p.q, version: p.version, loader: LOADERS_MC.includes(p.loader ?? "") ? p.loader : undefined, sort: p.sort, offset: p.offset, limit: p.limit,
    });
    return { total: r.total, limit: p.limit, offset: p.offset, items: r.hits.map(cfItem) };
  },
  async details(_kind, it) {
    return { ...it, ...cfItem(await api.cf<any>(`mod/${it.id}`)) };
  },
  async versions(kind, it, inst) {
    const loader = usesLoader(kind) && inst?.loader && LOADERS_MC.includes(inst.loader) ? inst.loader : undefined;
    const r = await api.cf<{ files: any[] }>(`mod/${it.id}/files`, { version: inst?.mc_version, loader });
    return r.files.map((f) => ({
      id: String(f.id),
      name: f.name,
      number: f.name,
      game_versions: (f.game_versions ?? []).filter((g: string) => /^\d/.test(g)),
      loaders: (f.game_versions ?? []).map((g: string) => g.toLowerCase()).filter((g: string) => LOADERS_MC.includes(g)),
      type: f.release_type,
      date: f.date,
      url: f.download_url ?? null,
      filename: f.file_name,
      size: f.size,
      deps: (f.dependencies ?? []).map(String),
      incompatible: (f.incompatible ?? []).map(String),
    }));
  },
  async project(id) {
    return cfItem(await api.cf<any>(`mod/${id}`));
  },
  async url(it, v) {
    if (v.url) return v.url;
    const d = await api.cf<{ url: string | null; page_url?: string }>(`mod/${it.id}/files/${v.id}/download`);
    if (!d.url) throw new Error(`EXTERNAL_PAGE:${d.page_url ?? it.page_url ?? ""}`);
    return d.url;
  },
};

export const SOURCES: Record<SourceId, Source> = { planetnation, modrinth, curseforge };

export function metaFor(it: Item, v: Version, inst: Instance | null, replaces?: string): ContentMeta | null {
  if (it.source === "planetnation") return null;
  return {
    provider: it.source,
    slug: it.slug || it.title,
    name: it.title,
    project_id: it.id,
    version_id: v.id,
    version_number: v.number ?? v.name,
    release_type: v.type,
    loaders: v.loaders.length ? v.loaders : inst?.loader ? [inst.loader] : [],
    mc_versions: v.game_versions.length ? v.game_versions : inst?.mc_version ? [inst.mc_version] : [],
    replaces,
  };
}

/**
 * Turn the user's selections into an install plan, adding required dependencies (mods) that the
 * instance doesn't already have — the same "review and confirm" step Prism shows.
 */
export async function plan(
  kind: ContentKind,
  picks: { item: Item; version: Version }[],
  inst: Instance,
  installedProjects: Set<string>,
  installedNames: Record<string, string> = {},
): Promise<PlanEntry[]> {
  const out: PlanEntry[] = [];
  const seen = new Set<string>(picks.map((p) => `${p.item.source}:${p.item.id}`));
  for (const { item, version } of picks) {
    const url = await SOURCES[item.source].url(item, version);
    out.push({ item, version, url, meta: metaFor(item, version, inst), dependency: false });
  }
  if (kind !== "mods") return out;
  const queue = out.map((e) => ({ source: e.item.source, deps: e.version.deps, pins: e.version.depVersions ?? {} }));
  while (queue.length) {
    const { source, deps, pins } = queue.shift()!;
    for (const dep of deps) {
      const key = `${source}:${dep}`;
      if (seen.has(key) || installedProjects.has(key)) continue;
      seen.add(key);
      try {
        const src = SOURCES[source];
        const item = await src.project(dep);
        // Use the exact build the author pinned when there is one (e.g. Iris → a specific Sodium).
        const pinned = source === "modrinth" && pins[dep] ? await pinnedVersion(pins[dep], inst, kind) : null;
        const v = pinned ?? bestVersion(await src.versions(kind, item, inst));
        if (!v) continue;
        const url = await src.url(item, v);
        out.push({ item, version: v, url, meta: metaFor(item, v, inst), dependency: true });
        queue.push({ source, deps: v.deps, pins: v.depVersions ?? {} });
      } catch {
        // A dependency that can't be resolved shouldn't block the rest.
      }
    }
  }
  // Cross-check declared incompatibilities against the instance and the rest of the plan.
  const names: Record<string, string> = { ...installedNames };
  for (const e of out) names[`${e.item.source}:${e.item.id}`] = e.item.title;
  const present = new Set([...installedProjects, ...out.map((e) => `${e.item.source}:${e.item.id}`)]);
  for (const e of out) {
    const hits = (e.version.incompatible ?? []).map((p) => `${e.item.source}:${p}`).filter((k) => present.has(k));
    if (hits.length) e.conflicts = hits.map((k) => names[k] ?? k.split(":")[1]);
  }
  return out;
}

// ---------------- maps, schematics, datapacks ----------------

/** Content that isn't a mod-folder file: maps go to saves/, schematics to the WorldEdit/Litematica
 *  folders, datapacks into one world. */
export const WORLD_KINDS: ContentKind[] = ["maps", "schematics", "datapacks"];

/** Best version for an instance, falling back to any version for maps and schematics (those usually
 *  load fine on newer Minecraft). */
export async function versionFor(kind: ContentKind, it: Item, inst: Instance | null): Promise<Version | null> {
  const src = SOURCES[it.source];
  const v = bestVersion(await src.versions(kind, it, inst));
  if (v || !inst || kind === "datapacks" || kind === "mods") return v;
  return bestVersion(await src.versions(kind, it, null));
}

export async function installWorldContent(kind: ContentKind, it: Item, v: Version, inst: Instance, world?: string | null): Promise<string> {
  const url = await SOURCES[it.source].url(it, v);
  if (kind === "maps") return api.installMap(inst.id, url, it.title, it.resource_pack_url ?? null);
  if (kind === "schematics") {
    const ext = (v.format ?? it.format ?? url.split("?")[0].split(".").pop() ?? "schem").toLowerCase();
    return api.installSchematic(inst.id, url, it.title, ["schem", "litematic", "schematic", "nbt"].includes(ext) ? ext : "schem");
  }
  if (kind === "datapacks") {
    if (!world) throw new Error("Pick a world for the datapack.");
    return api.installDatapack(inst.id, world, url, it.title);
  }
  throw new Error("Not a world content type.");
}


// ---------------- version ranges (same rules as the mod loaders) ----------------

function parseVer(v: string): { n: number[]; pre: string | null } | null {
  const m = v.trim().replace(/^v/, "").match(/^(\d+(?:\.\d+)*)(?:-([^+]*))?/);
  return m ? { n: m[1].split(".").map(Number), pre: m[2] ?? null } : null;
}
export function cmpVer(a: string, b: string): number | null {
  const x = parseVer(a), y = parseVer(b);
  if (!x || !y) return null;
  for (let i = 0; i < Math.max(x.n.length, y.n.length); i++) {
    const d = (x.n[i] ?? 0) - (y.n[i] ?? 0);
    if (d) return Math.sign(d);
  }
  if (x.pre === y.pre) return 0;
  if (x.pre === null) return 1;
  if (y.pre === null) return -1;
  return x.pre < y.pre ? -1 : 1;
}
function pred(p: string, v: string): boolean {
  p = p.trim();
  if (!p || p === "*") return true;
  const m = p.match(/^(>=|<=|>|<|=|~|\^)?(.*)$/)!;
  const op = m[1] ?? "", rest = m[2].trim();
  if (/[xX*]/.test(rest)) {
    const pre = rest.split(".").filter((s) => !/^[xX*]$/.test(s));
    const vp = v.split(/[.+-]/);
    return pre.every((s, i) => vp[i] === s);
  }
  const c = cmpVer(v, rest);
  if (c === null) return true;
  const n = parseVer(rest)!.n;
  switch (op) {
    case ">=": return c >= 0;
    case "<=": return c <= 0;
    case ">": return c > 0;
    case "<": return c < 0;
    case "~": return c >= 0 && (cmpVer(v, n.length >= 2 ? `${n[0]}.${n[1] + 1}` : `${n[0] + 1}`) ?? -1) < 0;
    case "^": return c >= 0 && (cmpVer(v, n[0] > 0 ? `${n[0] + 1}` : `0.${(n[1] ?? 0) + 1}`) ?? -1) < 0;
    default: return c === 0;
  }
}
/** Fabric-style range text: space = all must match, " or " = any. */
export function rangeOk(range: string | null | undefined, v: string): boolean {
  if (!range) return true;
  return range.split(" or ").some((alt) => alt.trim().split(/\s+/).every((p) => pred(p, v)));
}
/** The mod's own version hidden in a Modrinth version number like "mc26.3-0.9.2-fabric". */
export function modVersionOf(v: Version, mc?: string | null): string {
  const nums = (v.number ?? v.name).match(/\d+(?:\.\d+)+(?:-(?:alpha|beta|rc|pre)(?:[.-]?\d+)*)?/gi) ?? [];
  const skip = new Set([mc ?? "", ...v.game_versions]);
  return nums.find((n) => !skip.has(n) && !skip.has(n.split("-")[0])) ?? nums[0] ?? "";
}
