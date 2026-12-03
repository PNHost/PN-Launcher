<script lang="ts">
  import { fly, fade, slide } from "svelte/transition";
  import { flip } from "svelte/animate";
  import { app } from "../lib/app.svelte";
  import { api, type Instance } from "../lib/bridge";
  import { duration, ago, bytes, LOADER_LABEL } from "../lib/format";
  import Icon from "../components/Icon.svelte";
  import Modal from "../components/Modal.svelte";
  import CreateInstance from "../components/CreateInstance.svelte";
  import PlayButton from "../components/PlayButton.svelte";

  let creating = $state(false);
  let query = $state("");
  let selected = $state<Instance | null>(null);
  let tab = $state<"mods" | "resourcepacks" | "shaderpacks">("mods");
  let files = $state<{ file: string; enabled: boolean; size: number; raw: string }[] | null>(null);
  let confirmDelete = $state<Instance | null>(null);
  let renaming = $state<{ inst: Instance; name: string } | null>(null);
  let menu = $state<string | null>(null);

  app.refreshInstances();

  const shown = $derived(app.instances.filter((i) => !query || i.name.toLowerCase().includes(query.toLowerCase()) || i.mc_version?.includes(query)));

  async function loadFiles() {
    if (!selected) return;
    files = null;
    try {
      files = await api.instanceContent(selected.id, tab);
    } catch (e) {
      app.error(e);
      files = [];
    }
  }
  $effect(() => {
    selected;
    tab;
    loadFiles();
  });

  async function remove(f: string) {
    if (!selected) return;
    try {
      await api.removeContent(selected.id, tab, f);
      files = files?.filter((x) => x.raw !== f) ?? null;
    } catch (e) {
      app.error(e);
    }
  }

  async function doDelete() {
    const i = confirmDelete!;
    confirmDelete = null;
    try {
      await api.deleteInstance(i.id);
      if (selected?.id === i.id) selected = null;
      app.toast(`Deleted ${i.name}`, "success");
      app.refreshInstances();
    } catch (e) {
      app.error(e);
    }
  }

  async function doRename() {
    const r = renaming!;
    renaming = null;
    try {
      await api.renameInstance(r.inst.id, r.name);
      app.refreshInstances();
    } catch (e) {
      app.error(e);
    }
  }

  function getMore() {
    if (!selected) return;
    app.targetInstance = selected.id;
    app.browseKind = tab === "mods" ? "mods" : tab === "shaderpacks" ? "shaders" : "resourcepacks";
    app.go("browse");
  }

  const hue = (s: string) => [...s].reduce((a, c) => a + c.charCodeAt(0) * 31, 0) % 360;
</script>

<svelte:window onclick={() => (menu = null)} />

<div class="layout" class:withside={!!selected}>
  <div class="page">
    <div class="page-head">
      <div>
        <h1>Instances</h1>
        <p class="muted">Each instance is its own Minecraft install — version, loader, mods and worlds.</p>
      </div>
      <span class="spacer"></span>
      <div class="search">
        <Icon name="search" size={15} />
        <input class="input" placeholder="Search instances" bind:value={query} />
      </div>
      <button class="btn primary" onclick={() => (creating = true)}><Icon name="plus" size={16} /> New instance</button>
    </div>

    {#if !app.instances.length}
      <div class="empty" in:fade>
        <div class="big">🪐</div>
        <h2>No instances yet</h2>
        <p>Create one for any Minecraft Java version, or install a modpack from Browse.</p>
        <div class="row">
          <button class="btn primary" onclick={() => (creating = true)}><Icon name="plus" size={16} /> New instance</button>
          <button class="btn" onclick={() => { app.browseKind = "modpacks"; app.go("browse"); }}>Browse modpacks</button>
        </div>
      </div>
    {:else}
      <div class="grid inst-grid">
        {#each shown as inst, i (inst.id)}
          <div class="inst card hover" class:sel={selected?.id === inst.id} class:live={app.games[inst.id] === "running"} animate:flip={{ duration: 350 }} in:fly={{ y: 16, duration: 420, delay: Math.min(i, 10) * 40 }}>
            <button class="cover" style="--h:{hue(inst.name)}" onclick={() => (selected = inst)} aria-label="Details for {inst.name}">
              <span class="letter">{inst.name[0]?.toUpperCase()}</span>
              {#if inst.loader}<span class="chip loader">{LOADER_LABEL[inst.loader]}</span>{/if}
            </button>
            <div class="info">
              <div class="row" style="gap:6px">
                <h3 class="clamp-1" style="flex:1">{inst.name}</h3>
                <div class="menu-wrap">
                  <button class="btn ghost sm icon" aria-label="More" onclick={(e) => { e.stopPropagation(); menu = menu === inst.id ? null : inst.id; }}><Icon name="more" size={16} /></button>
                  {#if menu === inst.id}
                    <div class="menu" transition:fly={{ y: -6, duration: 160 }}>
                      <button onclick={() => (selected = inst)}><Icon name="layers" size={15} /> Manage content</button>
                      <button onclick={() => api.openInstanceFolder(inst.id).catch((e) => app.error(e))}><Icon name="folder" size={15} /> Open folder</button>
                      <button onclick={() => api.openPrism(inst.id).catch((e) => app.error(e))}><Icon name="settings" size={15} /> Advanced (Prism)</button>
                      <button onclick={() => (renaming = { inst, name: inst.name })}><Icon name="file" size={15} /> Rename</button>
                      <button class="red" onclick={() => (confirmDelete = inst)}><Icon name="trash" size={15} /> Delete</button>
                    </div>
                  {/if}
                </div>
              </div>
              <div class="dim small">Minecraft {inst.mc_version ?? "?"}{inst.loader_version ? ` · ${inst.loader_version}` : ""}</div>
              <div class="row foot">
                <span class="dim small">{inst.last_launch ? ago(inst.last_launch) : duration(inst.total_played)}</span>
                <span class="spacer"></span>
                <PlayButton {inst} size="sm" />
              </div>
            </div>
          </div>
        {/each}
      </div>
    {/if}
  </div>

  {#if selected}
    {@const s = selected}
    <aside class="side" transition:fly={{ x: 360, duration: 380 }}>
      <div class="side-head" style="--h:{hue(s.name)}">
        <button class="btn ghost sm icon close" aria-label="Close" onclick={() => (selected = null)}><Icon name="x" size={16} /></button>
        <div class="letter big">{s.name[0]?.toUpperCase()}</div>
        <h2 class="clamp-1">{s.name}</h2>
        <div class="row" style="justify-content:center;gap:6px">
          <span class="chip">{s.mc_version}</span>
          <span class="chip accent">{s.loader ? `${LOADER_LABEL[s.loader]} ${s.loader_version ?? ""}` : "Vanilla"}</span>
        </div>
        <div class="sideplay"><PlayButton inst={s} /></div>
      </div>
      <div class="seg tabs">
        <button class:on={tab === "mods"} onclick={() => (tab = "mods")}>Mods</button>
        <button class:on={tab === "resourcepacks"} onclick={() => (tab = "resourcepacks")}>Packs</button>
        <button class:on={tab === "shaderpacks"} onclick={() => (tab = "shaderpacks")}>Shaders</button>
      </div>
      <div class="files">
        {#if files === null}
          {#each Array(4) as _}<div class="skeleton" style="height:42px;border-radius:10px"></div>{/each}
        {:else}
          {#each files as f (f.raw)}
            <div class="frow" transition:slide={{ duration: 200 }}>
              <Icon name={tab === "mods" ? "file" : "image"} size={15} />
              <div class="clamp-1" style="flex:1" title={f.file}>{f.file}</div>
              <span class="dim small">{bytes(f.size)}</span>
              <button class="btn ghost sm icon" aria-label="Remove {f.file}" onclick={() => remove(f.raw)}><Icon name="trash" size={14} /></button>
            </div>
          {:else}
            <div class="dim" style="padding:18px 4px;text-align:center">Nothing here yet.</div>
          {/each}
        {/if}
      </div>
      {#if tab === "mods" && !s.loader}
        <p class="dim small" style="padding:0 4px 10px">This is a vanilla instance — create one with Fabric, Quilt, Forge or NeoForge to use mods.</p>
      {/if}
      <button class="btn primary" onclick={getMore}><Icon name="download" size={16} /> Get more from Planet Nation</button>
    </aside>
  {/if}
</div>

{#if creating}<CreateInstance onclose={() => (creating = false)} />{/if}

{#if confirmDelete}
  <Modal title="Delete instance?" onclose={() => (confirmDelete = null)} width={440}>
    <p class="muted">This permanently deletes <b style="color:var(--text)">{confirmDelete.name}</b>, including its worlds, mods and settings. This can't be undone.</p>
    {#snippet footer()}
      <button class="btn ghost" onclick={() => (confirmDelete = null)}>Cancel</button>
      <button class="btn danger" onclick={doDelete}><Icon name="trash" size={15} /> Delete forever</button>
    {/snippet}
  </Modal>
{/if}

{#if renaming}
  <Modal title="Rename instance" onclose={() => (renaming = null)} width={420}>
    <input class="input" bind:value={renaming.name} maxlength="100" onkeydown={(e) => e.key === "Enter" && doRename()} />
    {#snippet footer()}
      <button class="btn ghost" onclick={() => (renaming = null)}>Cancel</button>
      <button class="btn primary" onclick={doRename}>Save</button>
    {/snippet}
  </Modal>
{/if}

<style>
  .layout { height: 100%; display: grid; grid-template-columns: 1fr; }
  .layout.withside { grid-template-columns: 1fr 340px; }
  .search { position: relative; width: 240px; }
  .search :global(svg) { position: absolute; left: 12px; top: 11px; color: var(--text-3); }
  .search input { padding-left: 34px; }
  .inst-grid { grid-template-columns: repeat(auto-fill, minmax(220px, 1fr)); }
  .inst { overflow: visible; }
  .inst.sel { border-color: rgba(91, 140, 255, 0.6); box-shadow: 0 0 0 1px rgba(91, 140, 255, 0.4), 0 12px 40px rgba(91, 140, 255, 0.2); }
  .cover { position: relative; width: 100%; height: 110px; border: 0; border-radius: var(--radius) var(--radius) 0 0; cursor: pointer; display: grid; place-items: center; overflow: hidden; background: radial-gradient(circle at 30% 20%, hsl(var(--h) 70% 50% / 0.9), transparent 60%), linear-gradient(135deg, hsl(var(--h) 55% 30%), hsl(calc(var(--h) + 60) 55% 18%)); }
  .cover::after { content: ""; position: absolute; inset: 0; background-image: linear-gradient(rgba(255,255,255,0.06) 1px, transparent 1px), linear-gradient(90deg, rgba(255,255,255,0.06) 1px, transparent 1px); background-size: 16px 16px; opacity: 0.6; }
  .letter { font-size: 42px; font-weight: 900; color: rgba(255, 255, 255, 0.9); text-shadow: 0 6px 20px rgba(0, 0, 0, 0.4); transition: transform 0.4s var(--ease); z-index: 1; }
  .inst:hover .letter { transform: scale(1.15) rotate(-6deg); }
  .loader { position: absolute; top: 10px; left: 10px; z-index: 1; background: rgba(0, 0, 0, 0.45); border-color: rgba(255, 255, 255, 0.15); color: white; backdrop-filter: blur(8px); }
  .info { padding: 12px 14px 14px; display: grid; gap: 4px; }
  .small { font-size: 12px; }
  .foot { margin-top: 8px; }
  .menu-wrap { position: relative; }
  .menu { position: absolute; right: 0; top: 34px; z-index: 20; width: 200px; padding: 6px; border-radius: 12px; background: rgba(22, 29, 54, 0.98); border: 1px solid var(--border-strong); box-shadow: var(--shadow); }
  .menu button { display: flex; align-items: center; gap: 10px; width: 100%; height: 34px; padding: 0 10px; border: 0; border-radius: 8px; background: transparent; color: var(--text-2); font: 600 13px var(--font); cursor: pointer; text-align: left; }
  .menu button:hover { background: var(--surface-2); color: var(--text); }
  .menu .red:hover { background: rgba(255, 91, 122, 0.15); color: #ffb3c1; }
  .side { border-left: 1px solid var(--border); background: rgba(8, 11, 22, 0.55); display: flex; flex-direction: column; gap: 14px; padding: 16px; overflow-y: auto; }
  .side-head { position: relative; text-align: center; padding: 22px 16px 16px; border-radius: 16px; display: grid; gap: 8px; background: radial-gradient(circle at 50% 0%, hsl(var(--h) 70% 50% / 0.45), transparent 70%), var(--surface); border: 1px solid var(--border); }
  .side-head .close { position: absolute; top: 8px; right: 8px; }
  .letter.big { font-size: 52px; }
  .tabs { width: 100%; }
  .sideplay { margin-top: 12px; display: flex; justify-content: center; }
  .inst.live { border-color: rgba(61, 220, 151, 0.45); box-shadow: 0 0 0 1px rgba(61, 220, 151, 0.25), 0 12px 40px rgba(61, 220, 151, 0.12); }
  .tabs button { flex: 1; }
  .files { flex: 1; display: flex; flex-direction: column; gap: 6px; min-height: 120px; }
  .frow { display: flex; align-items: center; gap: 10px; padding: 8px 6px 8px 12px; border-radius: 10px; background: var(--surface); border: 1px solid var(--border); font-size: 13px; }
</style>
