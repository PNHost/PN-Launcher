<script lang="ts">
  // One instance, Prism-style: its mods / resource packs / shaders with names and sources from the
  // Prism .index metadata, enable/disable, remove, update checks, and "Download" into this instance.
  import { untrack } from "svelte";
  import { fly, slide } from "svelte/transition";
  import { flip } from "svelte/animate";
  import { app } from "../lib/app.svelte";
  import { api, type ContentFile, type Instance } from "../lib/bridge";
  import { mr } from "../lib/sources";
  import { checkUpdates, type UpdateInfo } from "../lib/updates";
  import { bytes, duration, ago, LOADER_LABEL } from "../lib/format";
  import Icon from "./Icon.svelte";
  import PlayButton from "./PlayButton.svelte";
  import ContentBrowser from "./ContentBrowser.svelte";
  import GameConsole from "./GameConsole.svelte";
  import InstanceSettings from "./InstanceSettings.svelte";
  import InstanceIcon from "./InstanceIcon.svelte";
  import CompatReport from "./CompatReport.svelte";
  import { fileUrl, type World, type Screenshot } from "../lib/bridge";

  let { inst, onback, initialTab = "content", openCrash = null }: {
    inst: Instance;
    onback: () => void;
    initialTab?: "content" | "console" | "worlds" | "screenshots" | "settings";
    openCrash?: string | null;
  } = $props();

  type Page = "content" | "console" | "worlds" | "screenshots" | "settings";
  const PAGES: { id: Page; label: string; icon: string }[] = [
    { id: "content", label: "Content", icon: "layers" },
    { id: "console", label: "Console", icon: "terminal" },
    { id: "worlds", label: "Worlds", icon: "globe" },
    { id: "screenshots", label: "Screenshots", icon: "image" },
    { id: "settings", label: "Settings", icon: "settings" },
  ];
  let page = $state<Page>(untrack(() => initialTab));
  let worlds = $state<World[] | null>(null);
  let shots = $state<Screenshot[] | null>(null);
  let viewer = $state<Screenshot | null>(null);
  let picInput = $state<HTMLInputElement>();

  $effect(() => {
    if (page === "worlds") api.worlds(inst.id).then((w) => (worlds = w)).catch(() => (worlds = []));
    if (page === "screenshots") api.screenshots(inst.id).then((x) => (shots = x)).catch(() => (shots = []));
  });

  async function pickPicture(e: Event) {
    const f = (e.target as HTMLInputElement).files?.[0];
    (e.target as HTMLInputElement).value = "";
    if (!f) return;
    if (f.size > 8 * 1024 * 1024) return app.toast("Pick an image under 8 MB.", "error");
    try {
      await api.setInstanceIcon(inst.id, new Uint8Array(await f.arrayBuffer()));
      await app.refreshInstances();
      app.toast("Instance picture updated", "success");
    } catch (err) {
      app.error(err);
    }
  }
  async function clearPicture() {
    try {
      await api.clearInstanceIcon(inst.id);
      await app.refreshInstances();
    } catch (err) {
      app.error(err);
    }
  }
  const live = $derived(app.instances.find((i) => i.id === inst.id) ?? inst);

  async function deleteShot(s: Screenshot) {
    app.confirm = {
      title: "Delete screenshot?",
      text: `${s.name} will be permanently deleted.`,
      ok: "Delete",
      danger: true,
      run: async () => {
        try {
          await api.deleteScreenshot(inst.id, s.name);
          shots = shots?.filter((x) => x !== s) ?? null;
          if (viewer === s) viewer = null;
        } catch (err) {
          app.error(err);
        }
      },
    };
  }

  type Folder = "mods" | "resourcepacks" | "shaderpacks" | "schematics";
  const TABS: { id: Folder; label: string; kind: "mods" | "resourcepacks" | "shaders" | "schematics"; icon: string }[] = [
    { id: "mods", label: "Mods", kind: "mods", icon: "sparkles" },
    { id: "resourcepacks", label: "Resource packs", kind: "resourcepacks", icon: "image" },
    { id: "shaderpacks", label: "Shaders", kind: "shaders", icon: "sparkles" },
    { id: "schematics", label: "Schematics", kind: "schematics", icon: "layers" },
  ];
  /** Schematic rows also remember their folder and which mod reads them. */
  let schemInfo = $state<Record<string, { folder: string; mod: string }>>({});
  // Worlds tab: datapacks per world, and which downloader is open.
  let openWorld = $state<string | null>(null);
  let packs = $state<{ file: string; size: number; folder: boolean }[] | null>(null);
  let worldBrowse = $state<{ kind: "maps" | "datapacks"; world: string | null } | null>(null);

  async function loadPacks(world: string) {
    packs = null;
    packs = await api.listDatapacks(inst.id, world).catch(() => []);
  }
  function toggleWorld(world: string) {
    openWorld = openWorld === world ? null : world;
    if (openWorld) loadPacks(openWorld);
  }
  async function removePack(world: string, file: string) {
    try {
      await api.removeDatapack(inst.id, world, file);
      packs = packs?.filter((p) => p.file !== file) ?? null;
    } catch (e) {
      app.error(e);
    }
  }
  function refreshWorlds() {
    api.worlds(inst.id).then((w) => (worlds = w)).catch(() => {});
    if (openWorld) loadPacks(openWorld);
  }
  let tab = $state<Folder>("mods");
  let files = $state<ContentFile[] | null>(null);
  let filter = $state("");
  let browsing = $state(false);
  let browseQuery = $state("");
  let checking = $state(false);
  let updates = $state<Record<string, UpdateInfo>>({});
  let updating = $state<Set<string>>(new Set());
  let icons = $state<Record<string, string>>({});

  const current = $derived(TABS.find((t) => t.id === tab)!);
  const shown = $derived((files ?? []).filter((f) => !filter || (f.meta?.name ?? f.file).toLowerCase().includes(filter.toLowerCase())));
  const updCount = $derived(Object.keys(updates).length);
  const running = $derived(app.games[inst.id] === "running");

  async function load() {
    files = null;
    updates = {};
    try {
      if (tab === "schematics") {
        const list = await api.listSchematics(inst.id);
        schemInfo = Object.fromEntries(list.map((x) => [x.folder + "/" + x.file, { folder: x.folder, mod: x.mod }]));
        files = list.map((x) => ({ file: x.file, raw: x.folder + "/" + x.file, enabled: true, size: x.size, meta: null }));
        return;
      }
      files = await api.instanceContent(inst.id, tab);
      // Icons for Modrinth-tracked content, in one request.
      const ids = [...new Set(files.filter((f) => f.meta?.provider === "modrinth" && f.meta.project_id).map((f) => f.meta!.project_id!))].filter((id) => !icons[id]);
      if (ids.length) {
        mr<any[]>(`/projects?ids=${encodeURIComponent(JSON.stringify(ids))}`)
          .then((ps) => ps.forEach((p) => p.icon_url && (icons[p.id] = p.icon_url)))
          .catch(() => {});
      }
    } catch (e) {
      app.error(e);
      files = [];
    }
  }
  $effect(() => {
    tab;
    load();
  });

  async function toggle(f: ContentFile) {
    try {
      const raw = await api.toggleContent(inst.id, tab, f.raw, !f.enabled);
      f.raw = raw;
      f.enabled = !f.enabled;
    } catch (e) {
      app.error(e);
    }
  }

  async function remove(f: ContentFile) {
    try {
      if (tab === "schematics") await api.removeSchematic(inst.id, schemInfo[f.raw].folder, f.file);
      else await api.removeContent(inst.id, tab, f.raw);
      files = files?.filter((x) => x !== f) ?? null;
      delete updates[f.raw];
    } catch (e) {
      app.error(e);
    }
  }

  async function check() {
    if (!files) return;
    checking = true;
    try {
      const list = await checkUpdates(inst, tab, files);
      updates = Object.fromEntries(list.map((u) => [u.file, u]));
      app.toast(list.length ? `${list.length} update${list.length === 1 ? "" : "s"} available` : "Everything is up to date", list.length ? "info" : "success");
    } catch (e) {
      app.error(e);
    } finally {
      checking = false;
    }
  }

  async function update(file: string) {
    const u = updates[file];
    if (!u) return;
    updating = new Set([...updating, file]);
    try {
      await api.installContent(inst.id, tab, u.entry.url, u.entry.item.title, u.entry.meta);
      delete updates[file];
    } catch (e) {
      app.error(e);
    } finally {
      updating.delete(file);
      updating = new Set(updating);
    }
  }

  async function updateAll() {
    for (const f of Object.keys(updates)) await update(f);
    app.toast("Updates installed", "success");
    load();
  }

  const srcLabel = { modrinth: "Modrinth", curseforge: "CurseForge" } as const;
  const hue = (s: string) => [...s].reduce((a, c) => a + c.charCodeAt(0) * 31, 0) % 360;
</script>

<div class="page" in:fly={{ x: 30, duration: 380 }}>
  <div class="head" style="--h:{hue(inst.name)}">
    <button class="btn ghost sm" onclick={onback}><Icon name="left" size={15} /> Instances</button>
    <div class="row" style="gap:16px;margin-top:10px">
      <div class="pic">
        <InstanceIcon inst={live} size={72} radius={20} />
        <button class="picbtn" aria-label="Change picture" title="Change picture" onclick={() => picInput?.click()}><Icon name="image" size={18} /></button>
        <input type="file" accept="image/png,image/jpeg,image/gif,image/webp" bind:this={picInput} onchange={pickPicture} hidden />
      </div>
      <div style="flex:1;min-width:0">
        <h1 class="clamp-1">{inst.name}</h1>
        <div class="row" style="gap:6px;margin-top:6px;flex-wrap:wrap">
          <span class="chip">Minecraft {inst.mc_version}</span>
          <span class="chip accent">{inst.loader ? `${LOADER_LABEL[inst.loader]} ${inst.loader_version ?? ""}` : "Vanilla"}</span>
          <span class="chip">{inst.last_launch ? `Played ${ago(inst.last_launch)}` : duration(inst.total_played)}</span>
        </div>
      </div>
      <div class="row">
        {#if live.icon_path}<button class="btn ghost sm" onclick={clearPicture}>Remove picture</button>{/if}
        <button class="btn" onclick={() => api.openInstanceFolder(inst.id).catch((e) => app.error(e))}><Icon name="folder" size={15} /> Folder</button>
        <PlayButton {inst} size="lg" />
      </div>
    </div>
  </div>

  <div class="pages">
    {#each PAGES as p}
      <button class:on={page === p.id} onclick={() => (page = p.id)}><Icon name={p.icon} size={15} /> {p.label}</button>
    {/each}
  </div>

  {#if page === "console"}
    <GameConsole {inst} {openCrash} />
  {:else if page === "settings"}
    <InstanceSettings inst={live} onchanged={load} />
  {:else if page === "worlds"}
    <div class="row" style="margin-bottom:12px">
      <span class="dim small">{worlds?.length ?? 0} worlds</span><span class="spacer"></span>
      <button class="btn sm" onclick={() => api.openGameFolder(inst.id, "saves").catch((e) => app.error(e))}><Icon name="folder" size={13} /> Saves folder</button>
      <button class="btn play sm" onclick={() => (worldBrowse = { kind: "maps", world: null })}><Icon name="plus" size={13} /> Download maps</button>
    </div>
    <div class="wgrid">
      {#if worlds === null}
        {#each Array(4) as _}<div class="skeleton" style="height:84px"></div>{/each}
      {:else}
        {#each worlds as w (w.folder)}
          <div class="world card" class:open={openWorld === w.folder}>
            <div class="whead">
              {#if w.icon && fileUrl(w.icon)}<img class="pixel" src={fileUrl(w.icon)} alt="" />{:else}<div class="ph big"><Icon name="globe" size={22} /></div>{/if}
              <div style="min-width:0;flex:1"><b class="clamp-1">{w.folder}</b><div class="dim small">Played {ago(w.modified)} · {bytes(w.size)}</div></div>
              <button class="btn sm" onclick={() => toggleWorld(w.folder)}><Icon name="file" size={13} /> Datapacks</button>
            </div>
            {#if openWorld === w.folder}
              <div class="packs" transition:slide={{ duration: 200 }}>
                {#if packs === null}<div class="skeleton" style="height:34px;border-radius:8px"></div>
                {:else}
                  {#each packs as pk (pk.file)}
                    <div class="pk"><Icon name={pk.folder ? "folder" : "file"} size={13} /><span class="clamp-1" style="flex:1">{pk.file}</span><span class="dim small">{pk.folder ? "folder" : bytes(pk.size)}</span>
                      <button class="btn ghost sm icon" aria-label="Remove {pk.file}" onclick={() => removePack(w.folder, pk.file)}><Icon name="trash" size={13} /></button></div>
                  {:else}<div class="dim small">No datapacks in this world.</div>{/each}
                {/if}
                <button class="btn primary sm" onclick={() => (worldBrowse = { kind: "datapacks", world: w.folder })}><Icon name="plus" size={13} /> Add datapacks</button>
              </div>
            {/if}
          </div>
        {:else}
          <div class="empty" style="grid-column:1/-1"><div class="big">🌍</div><p>No worlds yet — create one in-game.</p></div>
        {/each}
      {/if}
    </div>
  {:else if page === "screenshots"}
    <div class="row" style="margin-bottom:12px"><span class="dim small">{shots?.length ?? 0} screenshots · press F2 in-game</span><span class="spacer"></span><button class="btn sm" onclick={() => api.openGameFolder(inst.id, "screenshots").catch((e) => app.error(e))}><Icon name="folder" size={13} /> Folder</button></div>
    <div class="sgrid">
      {#if shots === null}
        {#each Array(6) as _}<div class="skeleton" style="aspect-ratio:16/9"></div>{/each}
      {:else}
        {#each shots as sh (sh.name)}
          <button class="shot" onclick={() => (viewer = sh)}>{#if fileUrl(sh.path)}<img src={fileUrl(sh.path)} alt={sh.name} loading="lazy" />{/if}<span>{ago(sh.modified)}</span></button>
        {:else}
          <div class="empty" style="grid-column:1/-1"><div class="big">📸</div><p>No screenshots yet.</p></div>
        {/each}
      {/if}
    </div>
  {:else}
  <div class="toolbar">
    <div class="seg">
      {#each TABS as t}<button class:on={tab === t.id} onclick={() => (tab = t.id)}>{t.label}</button>{/each}
    </div>
    <div class="search">
      <Icon name="search" size={14} />
      <input class="input" placeholder="Filter" bind:value={filter} />
    </div>
    <span class="spacer"></span>
    {#if tab !== "schematics"}
    <button class="btn" disabled={checking || !files?.length} onclick={check}>
      {#if checking}<div class="spin"></div>{:else}<Icon name="refresh" size={15} />{/if} Check for updates
    </button>
    {/if}
    {#if updCount}
      <button class="btn primary" transition:fly={{ x: 10, duration: 200 }} onclick={updateAll}><Icon name="download" size={15} /> Update all ({updCount})</button>
    {/if}
    <button class="btn play" onclick={() => { browseQuery = ""; browsing = true; }}><Icon name="plus" size={15} /> Download {current.label.toLowerCase()}</button>
  </div>

  {#if running}<div class="note"><Icon name="sparkles" size={14} /> The game is running — changes apply the next time you start it.</div>{/if}
  {#if tab === "schematics"}
    <div class="note"><Icon name="layers" size={14} /> Schematics need a building mod in this instance: <b>Litematica</b> (.litematic, .nbt) or <b>WorldEdit</b> (.schem — load with <code>//schem load name</code>).</div>
  {/if}
  {#if tab === "mods" && !inst.loader}
    <div class="note warn"><Icon name="key" size={14} /> This is a vanilla instance. Mods need Fabric, Quilt, Forge or NeoForge — create a modded instance to use them.</div>
  {/if}

  {#if tab === "mods"}
    <CompatReport inst={live} {files} onchanged={load} onsearch={(q) => { browseQuery = q; browsing = true; }} />
  {/if}

  <div class="list">
    {#if files === null}
      {#each Array(5) as _}<div class="skeleton" style="height:58px;border-radius:12px"></div>{/each}
    {:else if !files.length}
      <div class="empty">
        <div class="big">📦</div>
        <h2>No {current.label.toLowerCase()} yet</h2>
        <p>Download them from Modrinth, CurseForge or Planet Nation — the right version for this instance is picked for you.</p>
        <button class="btn play" onclick={() => { browseQuery = ""; browsing = true; }}><Icon name="plus" size={15} /> Download {current.label.toLowerCase()}</button>
      </div>
    {:else}
      <div class="lhead dim small"><span style="flex:1">{shown.length} {current.label.toLowerCase()}</span><span style="width:120px">Source</span><span style="width:70px">Size</span><span style="width:130px"></span></div>
      {#each shown as f (f.raw)}
        {@const u = updates[f.raw]}
        <div class="item" class:off={!f.enabled} animate:flip={{ duration: 250 }} transition:slide={{ duration: 200 }}>
          {#if f.meta?.project_id && icons[f.meta.project_id]}
            <img src={icons[f.meta.project_id]} alt="" />
          {:else}
            <div class="ph"><Icon name={tab === "mods" ? "file" : "image"} size={16} /></div>
          {/if}
          <div style="flex:1;min-width:0">
            <div class="row" style="gap:8px"><b class="clamp-1">{f.meta?.name ?? f.file}</b>{#if u}<span class="chip amber">Update → {u.entry.version.number ?? u.entry.version.name}</span>{/if}</div>
            <div class="dim small clamp-1">{f.meta?.version_number ? `${f.meta.version_number} · ` : ""}{f.file}</div>
          </div>
          <span class="src" style="width:120px">
            {#if tab === "schematics"}<span class="chip accent">{schemInfo[f.raw]?.mod}</span>{:else if f.meta?.provider}<span class="chip {f.meta.provider}">{srcLabel[f.meta.provider]}</span>{:else}<span class="dim small">Local file</span>{/if}
          </span>
          <span class="dim small" style="width:70px">{bytes(f.size)}</span>
          <div class="acts">
            {#if u}
              <button class="btn primary sm" disabled={updating.has(f.raw)} onclick={() => update(f.raw)}>{#if updating.has(f.raw)}<div class="spin" style="width:13px;height:13px"></div>{:else}Update{/if}</button>
            {/if}
            {#if tab !== "schematics"}<button class="switch" class:on={f.enabled} role="switch" aria-checked={f.enabled} aria-label="{f.enabled ? 'Disable' : 'Enable'} {f.meta?.name ?? f.file}" onclick={() => toggle(f)}><span></span></button>{/if}
            <button class="btn ghost sm icon" aria-label="Remove {f.meta?.name ?? f.file}" onclick={() => remove(f)}><Icon name="trash" size={14} /></button>
          </div>
        </div>
      {/each}
    {/if}
  </div>
  {/if}
</div>

{#if viewer}
  {@const v = viewer}
  <div class="lightbox" role="presentation" onclick={() => (viewer = null)} transition:fly={{ y: 10, duration: 200 }}>
    {#if fileUrl(v.path)}<img src={fileUrl(v.path)} alt={v.name} />{/if}
    <div class="lbbar" role="presentation" onclick={(e) => e.stopPropagation()}>
      <span>{v.name}</span><span class="spacer"></span>
      <button class="btn danger sm" onclick={() => deleteShot(v)}><Icon name="trash" size={13} /> Delete</button>
      <button class="btn sm" onclick={() => (viewer = null)}>Close</button>
    </div>
  </div>
{/if}

{#if browsing}
  <ContentBrowser {inst} kind={current.kind} installed={files ?? []} initialQuery={browseQuery} onclose={() => { browsing = false; browseQuery = ""; }} ondone={load} />
{/if}

{#if worldBrowse}
  {@const wb = worldBrowse}
  <ContentBrowser {inst} kind={wb.kind} world={wb.world} installed={[]} onclose={() => (worldBrowse = null)} ondone={refreshWorlds} />
{/if}

<style>
  .head { padding: 18px 22px 20px; border-radius: 20px; margin-bottom: 18px; background: radial-gradient(500px 200px at 90% 0%, hsl(var(--h) 70% 45% / 0.35), transparent 70%), var(--surface); border: 1px solid var(--border); }
  .pic { position: relative; flex: none; }
  .picbtn { position: absolute; inset: 0; display: grid; place-items: center; border: 0; border-radius: 20px; background: rgba(0, 0, 0, 0.5); color: white; opacity: 0; cursor: pointer; transition: opacity 0.2s; }
  .pic:hover .picbtn, .picbtn:focus-visible { opacity: 1; }
  .pages { display: flex; gap: 4px; margin-bottom: 16px; border-bottom: 1px solid var(--border); }
  .pages button { display: inline-flex; align-items: center; gap: 7px; height: 40px; padding: 0 14px; border: 0; border-bottom: 2px solid transparent; background: none; color: var(--text-2); font: 650 13.5px var(--font); cursor: pointer; transition: color 0.2s, border-color 0.2s; margin-bottom: -1px; }
  .pages button:hover { color: var(--text); }
  .pages button.on { color: white; border-bottom-color: var(--accent); }
  .wgrid { display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); gap: 10px; }
  .world { padding: 12px; }
  .world.open { grid-column: 1 / -1; }
  .whead { display: flex; align-items: center; gap: 12px; }
  .whead img, .ph.big { width: 56px; height: 56px; border-radius: 8px; flex: none; }
  .packs { display: grid; gap: 6px; margin-top: 12px; padding-top: 12px; border-top: 1px solid var(--border); justify-items: start; }
  .pk { width: 100%; display: flex; align-items: center; gap: 8px; padding: 6px 6px 6px 10px; border-radius: 8px; background: var(--surface); font-size: 13px; }
  .note code { font-family: var(--mono); background: rgba(0, 0, 0, 0.3); padding: 1px 6px; border-radius: 5px; }
  .sgrid { display: grid; grid-template-columns: repeat(auto-fill, minmax(220px, 1fr)); gap: 10px; }
  .shot { position: relative; aspect-ratio: 16/9; padding: 0; border: 1px solid var(--border); border-radius: 12px; overflow: hidden; background: rgba(0, 0, 0, 0.3); cursor: zoom-in; }
  .shot img { width: 100%; height: 100%; object-fit: cover; transition: transform 0.4s var(--ease); }
  .shot:hover img { transform: scale(1.05); }
  .shot span { position: absolute; left: 8px; bottom: 6px; font-size: 11px; color: white; text-shadow: 0 1px 4px black; }
  .lightbox { position: fixed; inset: 0; z-index: 95; display: grid; place-items: center; padding: 40px 40px 80px; background: rgba(3, 5, 12, 0.88); cursor: zoom-out; }
  .lightbox img { max-width: 100%; max-height: 100%; border-radius: 12px; box-shadow: var(--shadow); }
  .lbbar { position: fixed; left: 40px; right: 40px; bottom: 20px; display: flex; align-items: center; gap: 10px; cursor: default; }
  .empty .big { font-size: 40px; }
  .badge { width: 64px; height: 64px; border-radius: 18px; display: grid; place-items: center; font-size: 30px; font-weight: 900; background: linear-gradient(135deg, hsl(var(--h) 60% 40%), hsl(calc(var(--h) + 60) 60% 25%)); box-shadow: 0 10px 30px hsl(var(--h) 60% 30% / 0.5); flex: none; }
  .toolbar { display: flex; align-items: center; gap: 10px; margin-bottom: 14px; flex-wrap: wrap; }
  .search { position: relative; width: 200px; }
  .search :global(svg) { position: absolute; left: 12px; top: 12px; color: var(--text-3); }
  .search input { padding-left: 32px; }
  .note { display: flex; align-items: center; gap: 8px; padding: 9px 12px; margin-bottom: 12px; border-radius: 10px; font-size: 12.5px; background: rgba(91, 140, 255, 0.1); border: 1px solid rgba(91, 140, 255, 0.25); color: #b9cbff; }
  .note.warn { background: rgba(245, 185, 66, 0.1); border-color: rgba(245, 185, 66, 0.3); color: #fbd98e; }
  .list { display: flex; flex-direction: column; gap: 6px; }
  .lhead { display: flex; gap: 12px; padding: 0 12px 4px 62px; }
  .small { font-size: 12px; }
  .item { display: flex; align-items: center; gap: 12px; padding: 8px 10px 8px 12px; border-radius: 12px; background: var(--surface); border: 1px solid var(--border); transition: opacity 0.2s, border-color 0.2s; }
  .item:hover { border-color: var(--border-strong); }
  .item.off { opacity: 0.5; }
  .item > img, .ph { width: 38px; height: 38px; border-radius: 9px; object-fit: cover; flex: none; }
  .ph { display: grid; place-items: center; background: var(--surface-2); color: var(--text-3); }
  .acts { width: 130px; display: flex; align-items: center; justify-content: flex-end; gap: 6px; }
  .chip.modrinth { background: rgba(27, 217, 106, 0.12); border-color: rgba(27, 217, 106, 0.35); color: #8ef0b5; }
  .chip.curseforge { background: rgba(241, 100, 54, 0.12); border-color: rgba(241, 100, 54, 0.35); color: #ffb49a; }
  .switch { position: relative; width: 36px; height: 20px; border-radius: 20px; border: 0; background: rgba(255, 255, 255, 0.15); cursor: pointer; transition: background 0.2s; flex: none; }
  .switch span { position: absolute; top: 2px; left: 2px; width: 16px; height: 16px; border-radius: 50%; background: white; transition: transform 0.25s var(--ease); }
  .switch.on { background: var(--green); }
  .switch.on span { transform: translateX(16px); }
</style>
