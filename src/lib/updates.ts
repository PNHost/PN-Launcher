// Update checking for content installed from Modrinth/CurseForge (tracked via Prism's .index metadata).
import type { ContentFile, Instance } from "./bridge";
import type { ContentKind } from "./pn";
import { SOURCES, bestVersion, mr, metaFor, type Item, type PlanEntry, type Version } from "./sources";

export interface UpdateInfo {
  file: string;
  entry: PlanEntry;
}

const kindOf: Record<string, ContentKind> = { mods: "mods", resourcepacks: "resourcepacks", shaderpacks: "shaders" };

function itemFromMeta(f: ContentFile): Item {
  const m = f.meta!;
  return { id: m.project_id!, title: m.name ?? f.file, slug: (m.name ?? f.file).toLowerCase().replace(/[^a-z0-9]+/g, "-"), source: m.provider as Item["source"] };
}

export async function checkUpdates(inst: Instance, folder: string, files: ContentFile[]): Promise<UpdateInfo[]> {
  const kind = kindOf[folder];
  const out: UpdateInfo[] = [];
  const tracked = files.filter((f) => f.meta?.provider && f.meta.project_id && !f.meta.locked);

  // Modrinth: one request for everything, by file hash (what Prism does too).
  const mrFiles = tracked.filter((f) => f.meta!.provider === "modrinth" && f.meta!.hash && f.meta!.hash_format === "sha512");
  if (mrFiles.length) {
    const body: any = { hashes: mrFiles.map((f) => f.meta!.hash), algorithm: "sha512" };
    if (inst.mc_version) body.game_versions = [inst.mc_version];
    if (kind === "mods" && inst.loader) body.loaders = [inst.loader];
    const res = await mr<Record<string, any>>("/version_files/update", { method: "POST", body: JSON.stringify(body) }).catch(() => ({}) as Record<string, any>);
    for (const f of mrFiles) {
      const v = res[f.meta!.hash!];
      if (!v || v.id === f.meta!.version_id) continue;
      const file = v.files.find((x: any) => x.primary) ?? v.files[0];
      if (!file) continue;
      const version: Version = {
        id: v.id, name: v.name, number: v.version_number, game_versions: v.game_versions, loaders: v.loaders, type: v.version_type,
        date: v.date_published, url: file.url, filename: file.filename, size: file.size, deps: [],
      };
      const item = itemFromMeta(f);
      out.push({ file: f.raw, entry: { item, version, url: file.url, meta: metaFor(item, version, inst, f.raw), dependency: false } });
    }
  }

  // CurseForge: newest matching file per project.
  for (const f of tracked.filter((f) => f.meta!.provider === "curseforge")) {
    try {
      const item = itemFromMeta(f);
      const v = bestVersion(await SOURCES.curseforge.versions(kind, item, inst));
      if (!v || v.id === f.meta!.version_id) continue;
      const url = await SOURCES.curseforge.url(item, v);
      out.push({ file: f.raw, entry: { item, version: v, url, meta: metaFor(item, v, inst, f.raw), dependency: false } });
    } catch {
      // CurseForge unavailable — skip quietly.
    }
  }
  return out;
}
