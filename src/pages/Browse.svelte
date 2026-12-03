<script lang="ts">
  import { fly, fade } from "svelte/transition";
  import { app } from "../lib/app.svelte";
  import { api, openUrl, type Instance } from "../lib/bridge";
  import { RP_CATEGORIES, RP_RESOLUTIONS, type ContentKind } from "../lib/pn";
  import { SOURCES, bestVersion, plan, versionFor, installWorldContent, WORLD_KINDS, type Item, type SourceId, type Version } from "../lib/sources";
  import { compact, markdown, sanitize, bytes, LOADER_LABEL } from "../lib/format";
  import Icon from "../components/Icon.svelte";
  import Modal from "../components/Modal.svelte";
  import InstancePicker from "../components/InstancePicker.svelte";
  import WorldPicker from "../components/WorldPicker.svelte";

  const KINDS: { id: ContentKind; label: string; icon: string }[] = [
    { id: "modpacks", label: "Modpacks", icon: "layers" },
    { id: "mods", label: "Mods", icon: "sparkles" },
    { id: "shaders", label: "Shaders", icon: "sparkles" },
    { id: "resourcepacks", label: "Resource Packs", icon: "image" },
    { id: "maps", label: "Maps", icon: "globe" },
    { id: "schematics", label: "Schematics", icon: "layers" },
    { id: "datapacks", label: "Datapacks", icon: "file" },
  ];
  const SOURCE_TABS: { id: SourceId; label: string; color: string }[] = [
    { id: "planetnation", label: "Planet Nation", color: "#5b8cff" },
    { id: "modrinth", label: "Modrinth", color: "#1bd96a" },
    { id: "curseforge", label: "CurseForge", color: "#f16436" },
  ];

  let sourceId = $state<SourceId>((() => { try { return (localStorage.getItem("pn.source") as SourceId) || "planetnation"; } catch { return "planetnation"; } })());
  const source = $derived(SOURCES[sourceId]);
  let q = $state("");
  let version = $state("");
  let loader = $state("");
  let sort = $state("");
  let category = $state("");
  let resolution = $state("");
  let items = $state<Item[]>([]);
  let total = $state(0);
  let loading = $state(false);
  let failed = $state<string | null>(null);
  let detail = $state<Item | null>(null);
  let galleryIdx = $state(0);
  let picking = $state<Item | null>(null);
  let installing = $state<string | null>(null);
  /** Datapack waiting for a world to be picked. */
  let worldFor = $state<{ item: Item; inst: Instance } | null>(null);

  const target = $derived(app.instances.find((i) => i.id === app.targetInstance) ?? null);
  const releases = $derived(app.versions.filter((v) => v.type === "release").slice(0, 80));
  const kind = $derived(app.browseKind);
  app.loadVersions();
  if (!app.instances.length) app.refreshInstances();

  function setSource(s: SourceId) {
    sourceId = s;
    if (!SOURCES[s].kinds.includes(app.browseKind)) app.browseKind = SOURCES[s].kinds[0];
    loader = "";
    sort = "";
    try { localStorage.setItem("pn.source", s); } catch {}
  }

  // Preselect filters from the target instance.
  $effect(() => {
    if (target && kind !== "modpacks" && kind !== "resourcepacks") {
      version = target.mc_version ?? "";
      if (kind === "mods") loader = target.loader ?? "";
    }
  });

  let timer: ReturnType<typeof setTimeout>;
  let seq = 0;
  async function load(reset = true) {
    const my = ++seq;
    loading = true;
    failed = null;
    try {
      const k = kind;
      let r;
      if (sourceId === "planetnation" && k === "resourcepacks" && (category || resolution)) {
        // Planet Nation resource packs also filter by style and resolution.
        const { listContent } = await import("../lib/pn");
        const p = await listContent(k, { q: q || undefined, version: version || undefined, category: category || undefined, resolution: resolution || undefined, limit: 24, offset: reset ? 0 : items.length });
        r = { ...p, items: p.items.map((i) => ({ ...i, source: "planetnation" as const })) };
      } else {
        r = await source.search(k, { q: q || undefined, version: version || undefined, loader: loader || undefined, sort: sort || undefined, limit: 24, offset: reset ? 0 : items.length });
      }
      if (my !== seq) return;
      items = reset ? r.items : [...items, ...r.items];
      total = r.total;
    } catch (e) {
      if (my === seq) {
        failed = String((e as any)?.message ?? e);
        if (reset) items = [];
      }
    } finally {
      if (my === seq) loading = false;
    }
  }
  $effect(() => {
    sourceId; app.browseKind; q; version; loader; sort; category; resolution;
    clearTimeout(timer);
    timer = setTimeout(() => load(true), q ? 300 : 0);
  });

  function setKind(k: ContentKind) {
    app.browseKind = k;
    loader = "";
    category = "";
    resolution = "";
  }

  async function open(it: Item) {
    detail = it;
    galleryIdx = 0;
    packVersions = null;
    packVersion = "";
    if (kind === "modpacks" && it.source !== "planetnation") {
      SOURCES[it.source].versions(kind, it, null).then((vs) => {
        if (detail?.id !== it.id) return;
        packVersions = vs;
        packVersion = bestVersion(vs)?.id ?? "";
      }).catch(() => (packVersions = []));
    }
    try {
      const full = await source.details(kind, it);
      if (detail?.id === it.id) detail = full;
    } catch {}
  }

  const folder: Record<ContentKind, string> = { modpacks: "", mods: "mods", shaders: "shaderpacks", resourcepacks: "resourcepacks", maps: "", schematics: "", datapacks: "" };

  let packVersions = $state<Version[] | null>(null);
  let packVersion = $state<string>("");

  async function install(it: Item, inst?: Instance, versionId?: string, world?: string) {
    if (kind === "datapacks" && inst && !world) {
      worldFor = { item: it, inst };
      return;
    }
    installing = it.id;
    try {
      const src = SOURCES[it.source];
      if (WORLD_KINDS.includes(kind)) {
        if (!inst) return;
        const v = await versionFor(kind, it, inst);
        if (!v) throw new Error(`${it.title} has no version for Minecraft ${inst.mc_version}.`);
        const saved = await installWorldContent(kind, it, v, inst, world);
        app.toast(
          kind === "maps" ? `Added the world "${saved}" to ${inst.name}` : kind === "schematics" ? `Saved ${saved} to ${inst.name} — open it with ${/\.(litematic|nbt)$/i.test(saved) ? "Litematica" : "WorldEdit (//schem load)"}` : `Added ${it.title} to the world "${world}"`,
          "success",
        );
        return;
      }
      if (kind === "modpacks") {
        const vs = await src.versions(kind, it, null);
        const v = (versionId && vs.find((x) => x.id === versionId)) || bestVersion(vs);
        if (!v) throw new Error(`${it.title} has no downloadable version.`);
        const r = await api.installModpack(await src.url(it, v), it.title);
        if (r.blocked?.length)
          app.toast(`${r.blocked.length} file${r.blocked.length === 1 ? "" : "s"} in this pack can't be downloaded automatically (the author only allows downloads on CurseForge).`, "info", { label: "Open first", run: () => r.blocked[0].page_url && openUrl(r.blocked[0].page_url) });
        app.toast(`${it.title} is ready to play!`, "success", r.instance ? { label: "Play", run: () => app.launch(r.instance!) } : undefined);
        app.refreshInstances();
        return;
      }
      if (!inst) return;
      const v = bestVersion(await src.versions(kind, it, inst));
      if (!v) throw new Error(`${it.title} has no version for Minecraft ${inst.mc_version}${kind === "mods" && inst.loader ? ` with ${LOADER_LABEL[inst.loader]}` : ""}.`);
      const existing = await api.instanceContent(inst.id, folder[kind]).catch(() => []);
      const have = new Set(existing.filter((f) => f.meta?.provider && f.meta.project_id).map((f) => `${f.meta!.provider}:${f.meta!.project_id}`));
      const entries = await plan(kind, [{ item: it, version: v }], inst, have);
      for (const e of entries) {
        const old = existing.find((f) => f.meta?.provider === e.item.source && f.meta?.project_id === e.item.id);
        if (old && e.meta) e.meta.replaces = old.raw;
        await api.installContent(inst.id, folder[kind], e.url, e.item.title, e.meta);
      }
      const deps = entries.length - 1;
      app.toast(`Installed ${it.title} ${v.number ?? ""} into ${inst.name}${deps > 0 ? ` (+${deps} required ${deps === 1 ? "library" : "libraries"})` : ""}`, "success");
      if (kind === "mods") {
        const clash = entries.find((e) => e.conflicts?.length);
        const report = await api.checkMods(inst.id).catch(() => null);
        const errs = report?.issues.filter((i) => i.severity === "error") ?? [];
        if (errs.length || clash) {
          app.toast(clash ? `${it.title} isn't compatible with ${clash.conflicts!.join(", ")}.` : `${inst.name} now has ${errs.length} mod problem${errs.length === 1 ? "" : "s"}: ${errs[0].message}`, "error", {
            label: "Fix",
            run: () => { app.openInstance = { id: inst.id, tab: "content" }; app.go("instances"); },
          });
        }
      }
    } catch (e) {
      app.error(e);
    } finally {
      installing = null;
    }
  }

  function startInstall(it: Item) {
    if (kind === "modpacks") return install(it);
    if (target) return install(it, target);
    picking = it;
  }

  const loaderOptions = $derived(source.loaders[kind]);
  const compatVersions = $derived(picking?.game_versions ?? []);
  const compatLoaders = $derived(kind === "mods" ? (picking?.loaders ?? []).filter((l) => ["fabric", "quilt", "forge", "neoforge"].includes(l)) : []);
  const sourceColor = $derived(SOURCE_TABS.find((s) => s.id === sourceId)!.color);
</script>

<div class="page" style="--src:{sourceColor}">
  <div class="page-head">
    <div>
      <h1>Browse</h1>
      <p class="muted">Modpacks, mods, shaders and resource packs — installed straight into your instances.</p>
    </div>
    <span class="spacer"></span>
    <div class="sources" role="tablist" aria-label="Source">
      {#each SOURCE_TABS as s}
        <button role="tab" aria-selected={sourceId === s.id} class:on={sourceId === s.id} style="--c:{s.color}" onclick={() => setSource(s.id)}>
          <span class="sdot"></span>{s.label}
        </button>
      {/each}
    </div>
  </div>

  <div class="kinds">
    {#each KINDS.filter((k) => source.kinds.includes(k.id)) as k}
      <button class="kind" class:on={kind === k.id} onclick={() => setKind(k.id)}>
        <Icon name={k.icon} size={16} /> {k.label}
      </button>
    {/each}
  </div>

  {#if target && kind !== "modpacks"}
    <div class="target" in:fly={{ y: -8, duration: 300 }}>
      <Icon name="instances" size={16} /> Installing into <b>{target.name}</b> <span class="dim">({target.mc_version}{target.loader ? ` · ${LOADER_LABEL[target.loader]}` : ""})</span>
      <span class="spacer"></span>
      <button class="btn ghost sm" onclick={() => (app.targetInstance = null)}>Choose per item</button>
    </div>
  {/if}

  <div class="filters">
    <div class="search">
      <Icon name="search" size={15} />
      <input class="input" placeholder="Search {source.label} {KINDS.find((k) => k.id === kind)?.label.toLowerCase()}" bind:value={q} />
    </div>
    <select class="input" bind:value={version} style="width:140px">
      <option value="">All versions</option>
      {#each releases as v}<option value={v.version}>{v.version}</option>{/each}
    </select>
    {#if loaderOptions.length}
      <select class="input" bind:value={loader} style="width:140px">
        <option value="">All loaders</option>
        {#each loaderOptions as l}<option value={l}>{LOADER_LABEL[l] ?? l}</option>{/each}
      </select>
    {/if}
    {#if sourceId === "planetnation" && kind === "resourcepacks"}
      <select class="input" bind:value={category} style="width:140px">
        <option value="">All styles</option>
        {#each RP_CATEGORIES as c}<option value={c}>{c}</option>{/each}
      </select>
      <select class="input" bind:value={resolution} style="width:110px">
        <option value="">Any res.</option>
        {#each RP_RESOLUTIONS as r}<option value={r}>{r}</option>{/each}
      </select>
    {/if}
    {#if source.sorts.length}
      <select class="input" bind:value={sort} style="width:130px">
        <option value="">Sort: auto</option>
        {#each source.sorts as s}<option value={s.id}>{s.label}</option>{/each}
      </select>
    {/if}
    <span class="dim count">{loading ? "Loading…" : `${compact(total)} results`}</span>
  </div>

  {#if failed && !items.length}
    <div class="empty">
      <div class="big">🛰️</div>
      <h2>Couldn't load {source.label}</h2>
      <p>{failed}</p>
      <button class="btn" onclick={() => load(true)}><Icon name="refresh" size={15} /> Try again</button>
    </div>
  {:else if !items.length && loading}
    <div class="grid cgrid">{#each Array(8) as _}<div class="skeleton" style="height:230px"></div>{/each}</div>
  {:else if !items.length}
    <div class="empty" in:fade><div class="big">🔭</div><h2>Nothing found</h2><p>Try a different search or remove a filter.</p></div>
  {:else}
    {#key `${sourceId}:${kind}`}
      <div class="grid cgrid">
        {#each items as it, i (it.id)}
          <div class="citem card hover" in:fly={{ y: 18, duration: 420, delay: (i % 24) * 25 }}>
            <button class="cbody" onclick={() => open(it)}>
              <div class="ctop">
                <img src={it.icon_url || "/logo.png"} alt="" loading="lazy" />
                <div style="min-width:0;flex:1">
                  <h3 class="clamp-1">{it.title}</h3>
                  <div class="dim small clamp-1">by {it.author ?? "unknown"}</div>
                </div>
              </div>
              <p class="muted small clamp-2 desc">{it.short_description ?? ""}</p>
              <div class="tags">
                {#each (it.loaders?.length ? it.loaders : (it.categories ?? [])).slice(0, 2) as l}<span class="chip accent">{LOADER_LABEL[l] ?? l}</span>{/each}
                {#if it.resolution}<span class="chip">{it.resolution}</span>{/if}
                {#if it.format}<span class="chip accent">.{it.format}</span>{/if}
                {#if it.size}<span class="chip">{it.size.x}×{it.size.y}×{it.size.z}</span>{/if}
                {#if it.game_versions?.length}<span class="chip">{it.game_versions[0]}{it.game_versions.length > 1 ? ` +${it.game_versions.length - 1}` : ""}</span>{/if}
              </div>
            </button>
            <div class="cfoot">
              <span class="dim small row" style="gap:5px"><Icon name="download" size={13} />{compact(it.download_count)}</span>
              <span class="spacer"></span>
              <button class="btn primary sm" disabled={installing === it.id} onclick={() => startInstall(it)}>
                {#if installing === it.id}<div class="spin" style="width:14px;height:14px"></div>{:else}<Icon name="download" size={14} />{/if}
                {kind === "modpacks" ? "Install" : "Add"}
              </button>
            </div>
          </div>
        {/each}
      </div>
    {/key}
    {#if items.length < total}
      <div style="display:grid;place-items:center;margin-top:20px">
        <button class="btn" disabled={loading} onclick={() => load(false)}>{#if loading}<div class="spin"></div>{/if} Load more</button>
      </div>
    {/if}
  {/if}
  <p class="dim small credit">{#if sourceId === "modrinth"}Content from Modrinth.{:else if sourceId === "curseforge"}Content from CurseForge, provided through Planet Nation.{:else}Uploaded to Planet Nation by its creators.{/if}</p>
</div>

{#if detail}
  {@const d = detail}
  <Modal title={d.title} width={780} onclose={() => (detail = null)}>
    <div class="dhead">
      <img src={d.icon_url || "/logo.png"} alt="" />
      <div style="flex:1;min-width:0">
        <div class="muted">by {d.author ?? "unknown"} · {SOURCE_TABS.find((s) => s.id === d.source)?.label}</div>
        <div class="tags" style="margin-top:8px">
          {#each d.loaders ?? [] as l}<span class="chip accent">{LOADER_LABEL[l] ?? l}</span>{/each}
          {#each (d.game_versions ?? []).slice(0, 6) as v}<span class="chip">{v}</span>{/each}
          {#if d.size_bytes}<span class="chip">{bytes(d.size_bytes)}</span>{/if}
        </div>
      </div>
      <div class="col" style="gap:8px">
        {#if packVersions?.length}
          <select class="input" bind:value={packVersion} style="height:34px;font-size:12.5px;width:220px" aria-label="Modpack version">
            {#each packVersions.slice(0, 80) as v}<option value={v.id}>{v.number ?? v.name} · {v.game_versions.slice(0, 2).join(", ")}{v.type !== "release" ? ` (${v.type})` : ""}</option>{/each}
          </select>
        {/if}
        <button class="btn primary" disabled={installing === d.id} onclick={() => (kind === "modpacks" ? install(d, undefined, packVersion || undefined) : startInstall(d))}>
          {#if installing === d.id}<div class="spin"></div>{:else}<Icon name="download" size={16} />{/if}
          {kind === "modpacks" ? "Install modpack" : "Add to instance"}
        </button>
        {#if d.page_url}<button class="btn sm" onclick={() => openUrl(d.page_url!)}><Icon name="external" size={14} /> View page</button>{/if}
      </div>
    </div>
    {#if d.source === "planetnation" && (kind === "schematics" || kind === "maps")}
      <iframe class="preview3d" title="{d.title} in 3D" loading="lazy" allowfullscreen
        src="https://planetnation.org/{kind}/embed?id={encodeURIComponent(d.id)}{kind === 'schematics' ? '&spin=1' : ''}"></iframe>
      {#if kind === "schematics" && d.size}<p class="dim small" style="margin-top:8px">{d.size.x}×{d.size.y}×{d.size.z} blocks{d.block_count ? ` · ${d.block_count.toLocaleString()} blocks placed` : ""} · .{d.format} — {d.format === "litematic" || d.format === "nbt" ? "load it with Litematica" : "load it with WorldEdit: //schem load"}</p>{/if}
    {/if}
    {#if d.gallery?.length}
      <div class="gallery">
        {#key galleryIdx}<img src={d.gallery[galleryIdx]} alt="" in:fade={{ duration: 250 }} />{/key}
        {#if d.gallery.length > 1}
          <button class="gnav l" aria-label="Previous" onclick={() => (galleryIdx = (galleryIdx - 1 + d.gallery!.length) % d.gallery!.length)}><Icon name="left" /></button>
          <button class="gnav r" aria-label="Next" onclick={() => (galleryIdx = (galleryIdx + 1) % d.gallery!.length)}><Icon name="right" /></button>
          <div class="gdots">{#each d.gallery.slice(0, 12) as _, i}<span class:on={i === galleryIdx}></span>{/each}</div>
        {/if}
      </div>
    {/if}
    <div class="prose" style="margin-top:14px">
      {#if d.description_html}{@html sanitize(d.description_html)}{:else if d.description}{@html markdown(d.description)}{:else}<p>{d.short_description}</p>{/if}
    </div>
  </Modal>
{/if}

{#if worldFor}
  {@const w = worldFor}
  <WorldPicker inst={w.inst} title="Add {w.item.title} to a world" onclose={() => (worldFor = null)} onpick={(world) => { const job = w; worldFor = null; install(job.item, job.inst, undefined, world); }} />
{/if}

{#if picking}
  {@const p = picking}
  <InstancePicker
    title="Add {p.title}"
    subtitle="Pick the instance to install it into. The right version for that instance is chosen automatically."
    versions={compatVersions}
    loaders={compatLoaders}
    createPreset={{ version: compatVersions[0], loader: compatLoaders[0] }}
    onclose={() => (picking = null)}
    onpick={(inst) => { const item = p; picking = null; install(item, inst); }}
  />
{/if}

<style>
  .sources { display: inline-flex; padding: 4px; gap: 2px; background: rgba(0, 0, 0, 0.25); border: 1px solid var(--border); border-radius: 12px; }
  .sources button { display: inline-flex; align-items: center; gap: 8px; height: 32px; padding: 0 14px; border: 0; border-radius: 9px; background: transparent; color: var(--text-2); font: 650 13px var(--font); cursor: pointer; transition: all 0.25s var(--ease); }
  .sources button:hover { color: var(--text); }
  .sources button.on { color: white; background: color-mix(in srgb, var(--c) 28%, transparent); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--c) 60%, transparent); }
  .sdot { width: 8px; height: 8px; border-radius: 50%; background: var(--c); box-shadow: 0 0 10px var(--c); }
  .kinds { display: flex; gap: 8px; margin-bottom: 16px; flex-wrap: wrap; }
  .kind { display: inline-flex; align-items: center; gap: 8px; height: 40px; padding: 0 18px; border-radius: 12px; border: 1px solid var(--border); background: var(--surface); color: var(--text-2); font: 650 14px var(--font); cursor: pointer; transition: all 0.25s var(--ease); }
  .kind:hover { color: var(--text); border-color: var(--border-strong); transform: translateY(-1px); }
  .kind.on { background: var(--grad); color: white; border-color: transparent; box-shadow: 0 6px 22px rgba(91, 140, 255, 0.35); }
  .target { display: flex; align-items: center; gap: 8px; padding: 10px 12px 10px 14px; border-radius: 12px; margin-bottom: 14px; background: rgba(61, 220, 151, 0.08); border: 1px solid rgba(61, 220, 151, 0.25); color: #b9f5d9; }
  .filters { display: flex; gap: 10px; align-items: center; margin-bottom: 18px; flex-wrap: wrap; }
  .search { position: relative; flex: 1; min-width: 220px; }
  .search :global(svg) { position: absolute; left: 12px; top: 11px; color: var(--text-3); }
  .search input { padding-left: 34px; }
  .count { margin-left: auto; font-size: 12px; }
  .cgrid { grid-template-columns: repeat(auto-fill, minmax(240px, 1fr)); }
  .citem { display: flex; flex-direction: column; overflow: hidden; }
  .citem:hover { border-color: color-mix(in srgb, var(--src) 45%, transparent); }
  .cbody { flex: 1; padding: 14px 14px 10px; border: 0; background: none; color: var(--text); text-align: left; cursor: pointer; font: inherit; display: flex; flex-direction: column; gap: 10px; }
  .ctop { display: flex; gap: 12px; align-items: center; }
  .ctop img { width: 52px; height: 52px; border-radius: 12px; object-fit: cover; flex: none; background: rgba(0, 0, 0, 0.3); transition: transform 0.4s var(--ease); }
  .citem:hover .ctop img { transform: scale(1.08) rotate(-3deg); }
  .desc { min-height: 36px; line-height: 1.45; }
  .small { font-size: 12px; }
  .tags { display: flex; flex-wrap: wrap; gap: 6px; }
  .cfoot { display: flex; align-items: center; padding: 10px 14px 12px; border-top: 1px solid var(--border); }
  .credit { text-align: center; margin-top: 22px; }
  .dhead { display: flex; gap: 16px; align-items: flex-start; }
  .dhead > img { width: 76px; height: 76px; border-radius: 16px; object-fit: cover; flex: none; }
  .preview3d { width: 100%; aspect-ratio: 16/9; margin-top: 16px; border: 0; border-radius: 14px; background: rgba(0, 0, 0, 0.35); }
  .gallery { position: relative; margin-top: 16px; border-radius: 14px; overflow: hidden; background: rgba(0, 0, 0, 0.35); aspect-ratio: 16/9; display: grid; }
  .gallery img { grid-area: 1/1; width: 100%; height: 100%; object-fit: cover; }
  .gnav { position: absolute; top: 50%; transform: translateY(-50%); width: 38px; height: 38px; border-radius: 50%; border: 0; background: rgba(0, 0, 0, 0.5); color: white; display: grid; place-items: center; cursor: pointer; backdrop-filter: blur(8px); }
  .gnav.l { left: 10px; } .gnav.r { right: 10px; }
  .gdots { position: absolute; bottom: 10px; left: 0; right: 0; display: flex; justify-content: center; gap: 6px; }
  .gdots span { width: 7px; height: 7px; border-radius: 50%; background: rgba(255, 255, 255, 0.4); transition: all 0.3s; }
  .gdots span.on { width: 20px; border-radius: 4px; background: white; }
</style>
