// Content sources for Browse: Planet Nation, Modrinth and CurseForge behind one interface.
//  - Planet Nation: public API (no key).
//  - Modrinth: public API (no key), https://docs.modrinth.com
//  - CurseForge: needs an API key, so it goes through Planet Nation's relay on the panel, which
//    only answers callers signed in with Planet Nation (see panel-addon/).
import { api, type Instance } from "./bridge";
import { listContent, getContent, type ContentItem, type ContentKind, type Page } from "./pn";

export type SourceId = "planetnation" | "modrinth" | "curseforge";

export interface Item extends ContentItem {
  source: SourceId;
  description_html?: string;
  allow_distribution?: boolean;
}

export interface Download {
  url: string;
  name: string;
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
  loaders: Record<ContentKind, string[]>;
  sorts: { id: string; label: string }[];
  search(kind: ContentKind, p: SearchParams): Promise<Page<Item>>;
  details(kind: ContentKind, it: Item): Promise<Item>;
  /** The file(s) to install into `inst`: the item itself plus required dependencies (mods). */
  resolve(kind: ContentKind, it: Item, inst: Instance | null): Promise<Download[]>;
}

const LOADERS_MC = ["fabric", "quilt", "forge", "neoforge"];

// ---------------- Planet Nation ----------------
const planetnation: Source = {
  id: "planetnation",
  label: "Planet Nation",
  loaders: {
    modpacks: ["forge", "fabric", "quilt", "neoforge"],
    mods: ["forge", "fabric", "quilt", "neoforge", "babric", "javaagent"],
    shaders: ["iris", "optifine", "oculus", "canvas", "vanilla"],
    resourcepacks: [],
  },
  sorts: [],
  async search(kind, p) {
    const r = await listContent(kind, { q: p.q, version: p.version, loader: kind !== "resourcepacks" ? p.loader : undefined, limit: p.limit, offset: p.offset });
    return { ...r, items: r.items.map((i) => ({ ...i, source: "planetnation" as const })) };
  },
  async details(kind, it) {
    return { ...it, ...(await getContent(kind, it.id)), source: "planetnation" };
  },
  async resolve(_kind, it) {
    if (!it.download_url) throw new Error(`EXTERNAL_PAGE:${it.page_url ?? ""}`);
    return [{ url: it.download_url, name: it.title }];
  },
};

// ---------------- Modrinth ----------------
const MR = "https://api.modrinth.com/v2";
const MR_TYPE: Record<ContentKind, string> = { modpacks: "modpack", mods: "mod", shaders: "shader", resourcepacks: "resourcepack" };
/** Newest full releases first (e.g. 1.21.4), then snapshots and others. */
function sortVersions(v: string[]) {
  const rel = /^\d+(\.\d+)+$/;
  const r = [...v].reverse();
  return [...r.filter((x) => rel.test(x)), ...r.filter((x) => !rel.test(x))];
}
const MR_LOADER_CATS = new Set(["fabric", "quilt", "forge", "neoforge", "iris", "optifine", "canvas", "vanilla", "minecraft", "liteloader", "rift", "babric", "modloader", "bukkit", "paper"]);

async function mr<T>(path: string): Promise<T> {
  const r = await fetch(MR + path, { headers: { Accept: "application/json" } });
  if (!r.ok) throw new Error(r.status === 404 ? "Not found on Modrinth." : `Modrinth returned HTTP ${r.status}`);
  return r.json();
}

const modrinth: Source = {
  id: "modrinth",
  label: "Modrinth",
  loaders: { modpacks: LOADERS_MC, mods: LOADERS_MC, shaders: ["iris", "optifine", "canvas", "vanilla"], resourcepacks: [] },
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
    return {
      total: r.total_hits,
      limit: r.limit,
      offset: r.offset,
      items: r.hits.map((h: any): Item => ({
        source: "modrinth",
        id: h.project_id,
        title: h.title,
        author: h.author,
        short_description: h.description,
        icon_url: h.icon_url || null,
        page_url: `https://modrinth.com/${h.project_type}/${h.slug}`,
        download_count: h.downloads,
        game_versions: sortVersions(h.versions ?? []),
        loaders: (h.categories ?? []).filter((c: string) => MR_LOADER_CATS.has(c)),
        categories: (h.display_categories ?? []).filter((c: string) => !MR_LOADER_CATS.has(c)),
        gallery: h.gallery ?? [],
      })),
    };
  },
  async details(_kind, it) {
    const p = await mr<any>(`/project/${it.id}`);
    return {
      ...it,
      description: p.body,
      gallery: (p.gallery ?? []).map((g: any) => g.url),
      game_versions: sortVersions(p.game_versions ?? []),
      loaders: p.loaders ?? it.loaders,
    };
  },
  async resolve(kind, it, inst) {
    const out: Download[] = [];
    const seen = new Set<string>();
    const useLoader = kind === "mods" || kind === "modpacks";
    const pick = async (projectId: string, title: string, top: boolean) => {
      if (seen.has(projectId)) return;
      seen.add(projectId);
      const u = new URLSearchParams();
      if (inst?.mc_version) u.set("game_versions", JSON.stringify([inst.mc_version]));
      if (useLoader && inst?.loader) u.set("loaders", JSON.stringify([inst.loader]));
      const versions = await mr<any[]>(`/project/${projectId}/version?${u}`);
      const v = versions.find((x) => x.version_type === "release") ?? versions[0];
      if (!v) {
        if (top) throw new Error(inst ? `${title} has no version for Minecraft ${inst.mc_version}${useLoader && inst.loader ? ` with ${inst.loader}` : ""}.` : `${title} has no downloadable version.`);
        return;
      }
      const f = v.files.find((x: any) => x.primary) ?? v.files[0];
      out.push({ url: f.url, name: top ? title : f.filename });
      if (kind === "mods") {
        for (const d of v.dependencies ?? []) if (d.dependency_type === "required" && d.project_id) await pick(d.project_id, d.project_id, false);
      }
    };
    await pick(it.id, it.title, true);
    return out;
  },
};

// ---------------- CurseForge (via Planet Nation relay) ----------------
const curseforge: Source = {
  id: "curseforge",
  label: "CurseForge",
  loaders: { modpacks: LOADERS_MC, mods: LOADERS_MC, shaders: [], resourcepacks: [] },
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
    return { total: r.total, limit: p.limit, offset: p.offset, items: r.hits.map((h) => ({ ...h, id: String(h.id), source: "curseforge" as const })) };
  },
  async details(_kind, it) {
    const d = await api.cf<any>(`mod/${it.id}`);
    return { ...it, ...d, id: String(d.id), source: "curseforge" };
  },
  async resolve(kind, it, inst) {
    const out: Download[] = [];
    const seen = new Set<string>();
    const useLoader = (kind === "mods" || kind === "modpacks") && inst?.loader && LOADERS_MC.includes(inst.loader);
    const pick = async (modId: string, title: string, top: boolean) => {
      if (seen.has(modId)) return;
      seen.add(modId);
      const r = await api.cf<{ files: any[] }>(`mod/${modId}/files`, { version: inst?.mc_version, loader: useLoader ? inst!.loader : undefined });
      const f = r.files.find((x) => x.release_type === "release") ?? r.files[0];
      if (!f) {
        if (top) throw new Error(inst ? `${title} has no file for Minecraft ${inst.mc_version}.` : `${title} has no downloadable file.`);
        return;
      }
      let url: string | null = f.download_url;
      if (!url) {
        const d = await api.cf<{ url: string | null; page_url?: string }>(`mod/${modId}/files/${f.id}/download`);
        url = d.url;
        if (!url) {
          if (top) throw new Error(`EXTERNAL_PAGE:${d.page_url ?? it.page_url ?? ""}`);
          return;
        }
      }
      out.push({ url, name: top ? title : f.file_name || f.name });
      if (kind === "mods") for (const dep of f.dependencies ?? []) await pick(String(dep), String(dep), false);
    };
    await pick(it.id, it.title, true);
    return out;
  },
};

export const SOURCES: Record<SourceId, Source> = { planetnation, modrinth, curseforge };
