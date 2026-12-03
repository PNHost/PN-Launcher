<script lang="ts">
  // One instance, Prism-style: its mods / resource packs / shaders with names and sources from the
  // Prism .index metadata, enable/disable, remove, update checks, and "Download" into this instance.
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

  let { inst, onback }: { inst: Instance; onback: () => void } = $props();

  type Folder = "mods" | "resourcepacks" | "shaderpacks";
  const TABS: { id: Folder; label: string; kind: "mods" | "resourcepacks" | "shaders"; icon: string }[] = [
    { id: "mods", label: "Mods", kind: "mods", icon: "sparkles" },
    { id: "resourcepacks", label: "Resource packs", kind: "resourcepacks", icon: "image" },
    { id: "shaderpacks", label: "Shaders", kind: "shaders", icon: "sparkles" },
  ];
  let tab = $state<Folder>("mods");
  let files = $state<ContentFile[] | null>(null);
  let filter = $state("");
  let browsing = $state(false);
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
      await api.removeContent(inst.id, tab, f.raw);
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
      <div class="badge">{inst.name[0]?.toUpperCase()}</div>
      <div style="flex:1;min-width:0">
        <h1 class="clamp-1">{inst.name}</h1>
        <div class="row" style="gap:6px;margin-top:6px;flex-wrap:wrap">
          <span class="chip">Minecraft {inst.mc_version}</span>
          <span class="chip accent">{inst.loader ? `${LOADER_LABEL[inst.loader]} ${inst.loader_version ?? ""}` : "Vanilla"}</span>
          <span class="chip">{inst.last_launch ? `Played ${ago(inst.last_launch)}` : duration(inst.total_played)}</span>
        </div>
      </div>
      <div class="row">
        <button class="btn" onclick={() => api.openInstanceFolder(inst.id).catch((e) => app.error(e))}><Icon name="folder" size={15} /> Folder</button>
        <PlayButton {inst} size="lg" />
      </div>
    </div>
  </div>

  <div class="toolbar">
    <div class="seg">
      {#each TABS as t}<button class:on={tab === t.id} onclick={() => (tab = t.id)}>{t.label}</button>{/each}
    </div>
    <div class="search">
      <Icon name="search" size={14} />
      <input class="input" placeholder="Filter" bind:value={filter} />
    </div>
    <span class="spacer"></span>
    <button class="btn" disabled={checking || !files?.length} onclick={check}>
      {#if checking}<div class="spin"></div>{:else}<Icon name="refresh" size={15} />{/if} Check for updates
    </button>
    {#if updCount}
      <button class="btn primary" transition:fly={{ x: 10, duration: 200 }} onclick={updateAll}><Icon name="download" size={15} /> Update all ({updCount})</button>
    {/if}
    <button class="btn play" onclick={() => (browsing = true)}><Icon name="plus" size={15} /> Download {current.label.toLowerCase()}</button>
  </div>

  {#if running}<div class="note"><Icon name="sparkles" size={14} /> The game is running — changes apply the next time you start it.</div>{/if}
  {#if tab === "mods" && !inst.loader}
    <div class="note warn"><Icon name="key" size={14} /> This is a vanilla instance. Mods need Fabric, Quilt, Forge or NeoForge — create a modded instance to use them.</div>
  {/if}

  <div class="list">
    {#if files === null}
      {#each Array(5) as _}<div class="skeleton" style="height:58px;border-radius:12px"></div>{/each}
    {:else if !files.length}
      <div class="empty">
        <div class="big">📦</div>
        <h2>No {current.label.toLowerCase()} yet</h2>
        <p>Download them from Modrinth, CurseForge or Planet Nation — the right version for this instance is picked for you.</p>
        <button class="btn play" onclick={() => (browsing = true)}><Icon name="plus" size={15} /> Download {current.label.toLowerCase()}</button>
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
            {#if f.meta?.provider}<span class="chip {f.meta.provider}">{srcLabel[f.meta.provider]}</span>{:else}<span class="dim small">Local file</span>{/if}
          </span>
          <span class="dim small" style="width:70px">{bytes(f.size)}</span>
          <div class="acts">
            {#if u}
              <button class="btn primary sm" disabled={updating.has(f.raw)} onclick={() => update(f.raw)}>{#if updating.has(f.raw)}<div class="spin" style="width:13px;height:13px"></div>{:else}Update{/if}</button>
            {/if}
            <button class="switch" class:on={f.enabled} role="switch" aria-checked={f.enabled} aria-label="{f.enabled ? 'Disable' : 'Enable'} {f.meta?.name ?? f.file}" onclick={() => toggle(f)}><span></span></button>
            <button class="btn ghost sm icon" aria-label="Remove {f.meta?.name ?? f.file}" onclick={() => remove(f)}><Icon name="trash" size={14} /></button>
          </div>
        </div>
      {/each}
    {/if}
  </div>
</div>

{#if browsing}
  <ContentBrowser {inst} kind={current.kind} installed={files ?? []} onclose={() => (browsing = false)} ondone={load} />
{/if}

<style>
  .head { padding: 18px 22px 20px; border-radius: 20px; margin-bottom: 18px; background: radial-gradient(500px 200px at 90% 0%, hsl(var(--h) 70% 45% / 0.35), transparent 70%), var(--surface); border: 1px solid var(--border); }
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
