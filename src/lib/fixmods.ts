// Fixing mod compatibility problems by trying real versions and re-checking — the same way you'd
// do it by hand, but automatic: author-pinned builds first, then versions matching the declared
// range, newest first. Every attempt is verified with the jar-level compatibility check, and the
// original file is put back if nothing fits.
import { api, type CompatIssue, type CompatReport, type ContentFile, type Instance } from "./bridge";
import { SOURCES, metaFor, mrVersion, mr, pinnedVersion, rangeOk, modVersionOf, cmpVer, type Item, type Version } from "./sources";

const MAX_TRIES = 5;

async function modrinthProject(idOrSlug: string): Promise<Item | null> {
  try {
    return await SOURCES.modrinth.project(idOrSlug);
  } catch {
    return null;
  }
}

/** The installed file that belongs to a Modrinth project (via Prism's .index metadata). */
function fileOf(files: ContentFile[], projectId: string) {
  return files.find((f) => f.meta?.provider === "modrinth" && f.meta.project_id === projectId) ?? null;
}

async function install(inst: Instance, item: Item, v: Version, replaces: string | null): Promise<string> {
  const url = await SOURCES.modrinth.url(item, v);
  return api.installContent(inst.id, "mods", url, item.title, metaFor(item, v, inst, replaces ?? undefined));
}

/**
 * Tries candidate versions of one project until the instance checks clean for that project.
 * `bad(report, file)` says whether the report still has a problem caused by/for the new file.
 */
async function trial(
  inst: Instance,
  item: Item,
  candidates: Version[],
  current: ContentFile | null,
  bad: (r: CompatReport, file: string) => boolean,
): Promise<{ ok: boolean; version?: Version; tried: number }> {
  const original = current?.meta?.version_id ? await pinnedVersion(current.meta.version_id, inst, "mods") : null;
  let replaces = current?.raw ?? null;
  let tried = 0;
  for (const v of candidates.slice(0, MAX_TRIES)) {
    tried++;
    const file = await install(inst, item, v, replaces);
    const report = await api.checkMods(inst.id);
    if (!bad(report, file)) return { ok: true, version: v, tried };
    replaces = file;
  }
  // Nothing fit — put the original back (or remove the last attempt if there was none).
  if (original && replaces) await install(inst, item, original, replaces);
  else if (replaces && !current) await api.removeContent(inst.id, "mods", replaces);
  return { ok: false, tried };
}

const touches = (i: CompatIssue, file: string) => i.severity === "error" && (i.file === file || i.other_file === file);

/** "X needs Y" / "X needs Y 0.9.x but Z is installed": get a Y that X accepts. */
export async function fixDependency(inst: Instance, files: ContentFile[], issue: CompatIssue): Promise<string> {
  const dep = issue.needs!;
  const item = dep === "fabric-api" ? ((await fabricApiProject(inst))?.item ?? null) : await modrinthProject(dep);
  if (!item) throw new Error(`NOT_FOUND:${dep}`);
  const mc = inst.mc_version;

  // 1. The exact build the dependent mod's author pinned on Modrinth.
  const dependent = files.find((f) => f.raw === issue.file || f.file === issue.file);
  let pinned: Version | null = null;
  if (dependent?.meta?.provider === "modrinth" && dependent.meta.version_id) {
    try {
      const dv = mrVersion(await mr<any>(`/version/${dependent.meta.version_id}`));
      const pin = dv.depVersions?.[item.id];
      if (pin) pinned = await pinnedVersion(pin, inst, "mods");
    } catch {}
  }
  // 2. Versions for this instance that satisfy the declared range, newest first.
  const all = await SOURCES.modrinth.versions("mods", item, inst);
  const inRange = all.filter((v) => rangeOk(issue.range, modVersionOf(v, mc)));
  const candidates = [...(pinned ? [pinned] : []), ...inRange.filter((v) => v.id !== pinned?.id)];
  if (!candidates.length) throw new Error(`No ${item.title} version for Minecraft ${mc} matches what ${issue.mod_name} needs (${issue.range ?? "any"}).`);

  const r = await trial(inst, item, candidates, fileOf(files, item.id), (report, file) =>
    report.issues.some((i) => touches(i, file) || (i.severity === "error" && i.needs === dep && (i.kind === "missing" || i.kind === "version"))),
  );
  if (!r.ok) throw new Error(`Tried ${r.tried} versions of ${item.title}, but none work with your other mods. Your previous setup was restored.`);
  return `Installed ${item.title} ${modVersionOf(r.version!, mc) || r.version!.number} — works with ${issue.mod_name}.`;
}

/** "X doesn't work with Y": find versions where they do — a newer Y first, else an older X. */
export async function fixClash(inst: Instance, files: ContentFile[], issue: CompatIssue): Promise<string> {
  const mc = inst.mc_version;
  const clashGone = (report: CompatReport, file: string) =>
    report.issues.some((i) => touches(i, file) || (i.kind === "breaks" && (i.file === issue.file || i.other_file === issue.other_file)));

  // a) Update the other mod (e.g. a newer Iris) if a newer version exists.
  const otherFile = files.find((f) => f.raw === issue.other_file || f.file === issue.other_file);
  if (otherFile?.meta?.provider === "modrinth" && otherFile.meta.project_id) {
    const other = await modrinthProject(otherFile.meta.project_id);
    if (other) {
      const cur = otherFile.meta.version_number ?? "";
      const newer = (await SOURCES.modrinth.versions("mods", other, inst)).filter((v) => (cmpVer(modVersionOf(v, mc), modVersionOf({ ...v, number: cur }, mc)) ?? 0) > 0);
      if (newer.length) {
        const r = await trial(inst, other, newer, otherFile, clashGone);
        if (r.ok) return `Updated ${other.title} to ${modVersionOf(r.version!, mc) || r.version!.number}.`;
      }
    }
  }
  // b) Use an older version of the mod that declares the clash (e.g. an older Sodium).
  const selfFile = files.find((f) => f.raw === issue.file || f.file === issue.file);
  if (selfFile?.meta?.provider === "modrinth" && selfFile.meta.project_id) {
    const self = await modrinthProject(selfFile.meta.project_id);
    if (self) {
      const cur = selfFile.meta.version_number ?? "";
      const older = (await SOURCES.modrinth.versions("mods", self, inst)).filter((v) => (cmpVer(modVersionOf(v, mc), modVersionOf({ ...v, number: cur }, mc)) ?? 0) < 0);
      if (older.length) {
        const r = await trial(inst, self, older, selfFile, clashGone);
        if (r.ok) return `Switched ${self.title} to ${modVersionOf(r.version!, mc) || r.version!.number}, which works with ${issue.other_file?.split(/[-_]/)[0] ?? "your other mods"}.`;
      }
    }
  }
  throw new Error("No compatible combination found on Modrinth. Disable one of the two mods for now.");
}

// ---------------- Fabric API ----------------

/** Which "Fabric API" an instance should use: Quilt's own (QSL) when it exists for that
 *  Minecraft version, otherwise Fabric API (Quilt runs Fabric API fine). */
export async function fabricApiProject(inst: Instance): Promise<{ item: Item; version: Version } | null> {
  const slugs = inst.loader === "quilt" ? ["qsl", "fabric-api"] : ["fabric-api"];
  for (const slug of slugs) {
    const item = await modrinthProject(slug);
    if (!item) continue;
    // (Quilt instances also see Fabric builds — see SOURCES.modrinth.versions.)
    const vs = await SOURCES.modrinth.versions("mods", item, inst);
    const v = vs.find((x) => x.type === "release") ?? vs[0];
    if (v) return { item, version: v };
  }
  return null;
}

/** Makes sure the instance has the Fabric API build for its Minecraft version (installs or
 *  replaces it). Returns a message, or null when nothing needed doing. */
export async function ensureFabricApi(inst: Instance, files?: ContentFile[]): Promise<string | null> {
  if (inst.loader !== "fabric" && inst.loader !== "quilt") return null;
  const list = files ?? (await api.instanceContent(inst.id, "mods"));
  const pick = await fabricApiProject(inst);
  if (!pick) return null;
  const current =
    fileOf(list, pick.item.id) ??
    list.find((f) => /^(fabric-api|qfapi|quilted-fabric-api)[-_]/i.test(f.file)) ??
    null;
  if (current?.meta?.version_id === pick.version.id) return null;
  if (current && !current.meta?.version_id) {
    // An untracked Fabric API: replace it only if it's for another Minecraft version.
    const mc = inst.mc_version ?? "";
    if (current.file.includes(mc)) return null;
  }
  await install(inst, pick.item, pick.version, current?.raw ?? null);
  return `${current ? "Updated" : "Added"} ${pick.item.title} ${modVersionOf(pick.version, inst.mc_version) || pick.version.number} for Minecraft ${inst.mc_version}.`;
}

/** A mod made for another Minecraft version: get its build for this instance. */
export async function fixGameVersion(inst: Instance, files: ContentFile[], issue: CompatIssue): Promise<string> {
  const f = files.find((x) => x.raw === issue.file || x.file === issue.file);
  const item =
    (f?.meta?.provider === "modrinth" && f.meta.project_id ? await modrinthProject(f.meta.project_id) : null) ??
    (issue.mod_id ? await modrinthProject(issue.mod_id) : null);
  if (!item) throw new Error(`NOT_FOUND:${issue.mod_id ?? issue.mod_name}`);
  const vs = await SOURCES.modrinth.versions("mods", item, inst);
  if (!vs.length) throw new Error(`${item.title} isn't available for Minecraft ${inst.mc_version} yet.`);
  const ordered = [...vs.filter((v) => v.type === "release"), ...vs.filter((v) => v.type !== "release")];
  const r = await trial(inst, item, ordered, f ?? null, (report, file) =>
    report.issues.some((i) => i.severity === "error" && i.file === file && (i.kind === "minecraft" || i.kind === "loader")),
  );
  if (!r.ok) throw new Error(`Couldn't find a ${item.title} build that works on Minecraft ${inst.mc_version}.`);
  return `Switched ${item.title} to ${modVersionOf(r.version!, inst.mc_version) || r.version!.number} for Minecraft ${inst.mc_version}.`;
}
