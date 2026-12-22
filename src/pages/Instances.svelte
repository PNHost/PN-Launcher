<script lang="ts">
  import { fly, fade } from "svelte/transition";
  import { flip } from "svelte/animate";
  import { app } from "../lib/app.svelte";
  import { api, type Instance } from "../lib/bridge";
  import { duration, ago, LOADER_LABEL } from "../lib/format";
  import Icon from "../components/Icon.svelte";
  import Modal from "../components/Modal.svelte";
  import CreateInstance from "../components/CreateInstance.svelte";
  import PlayButton from "../components/PlayButton.svelte";
  import InstanceView from "../components/InstanceView.svelte";

  let creating = $state(false);
  let query = $state("");
  let selected = $state<Instance | null>(null);
  let initialTab = $state<"content" | "console" | "worlds" | "screenshots" | "settings">("content");
  let openCrash = $state<string | null>(null);
  import InstanceIcon from "../components/InstanceIcon.svelte";

  $effect(() => {
    const o = app.openInstance;
    const inst = o && app.instances.find((i) => i.id === o.id);
    if (o && inst) {
      initialTab = o.tab;
      openCrash = o.crash ?? null;
      selected = inst;
      app.openInstance = null;
    }
  });
  function openView(inst: Instance) {
    initialTab = "content";
    openCrash = null;
    selected = inst;
  }
  let confirmDelete = $state<Instance | null>(null);
  let renaming = $state<{ inst: Instance; name: string } | null>(null);
  let menu = $state<string | null>(null);

  app.refreshInstances();

  const shown = $derived(app.instances.filter((i) => !query || i.name.toLowerCase().includes(query.toLowerCase()) || i.mc_version?.includes(query)));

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



  const hue = (s: string) => [...s].reduce((a, c) => a + c.charCodeAt(0) * 31, 0) % 360;
</script>

<svelte:window onclick={() => (menu = null)} />

{#if selected}
  {#key selected.id + initialTab + (openCrash ?? "")}<InstanceView inst={selected} {initialTab} {openCrash} onback={() => (selected = null)} />{/key}
{:else}
<div class="layout">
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
          <div class="inst card hover" class:live={app.games[inst.id] === "running"} animate:flip={{ duration: 350 }} in:fly={{ y: 16, duration: 420, delay: Math.min(i, 10) * 40 }}>
            <button class="cover" style="--h:{hue(inst.name)}" onclick={() => openView(inst)} aria-label="Details for {inst.name}">
              <InstanceIcon {inst} cover />
              {#if inst.loader}<span class="chip loader">{LOADER_LABEL[inst.loader]}</span>{/if}
            </button>
            <div class="info">
              <div class="row title">
                <h3 class="clamp-2" title={inst.name}>{inst.name}</h3>
                <div class="menu-wrap">
                  <button class="btn ghost sm icon" aria-label="More" onclick={(e) => { e.stopPropagation(); menu = menu === inst.id ? null : inst.id; }}><Icon name="more" size={16} /></button>
                  {#if menu === inst.id}
                    <div class="menu" transition:fly={{ y: -6, duration: 160 }}>
                      <button onclick={() => openView(inst)}><Icon name="layers" size={15} /> Mods & content</button>
                      <button onclick={() => api.openInstanceFolder(inst.id).catch((e) => app.error(e))}><Icon name="folder" size={15} /> Open folder</button>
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

</div>
{/if}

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
  .search { position: relative; width: 240px; }
  .search :global(svg) { position: absolute; left: 12px; top: 11px; color: var(--text-3); }
  .search input { padding-left: 34px; }
  .inst-grid { grid-template-columns: repeat(auto-fill, minmax(220px, 1fr)); }
  .inst { overflow: visible; }
  .cover { position: relative; width: 100%; height: 110px; border: 0; border-radius: var(--radius) var(--radius) 0 0; cursor: pointer; display: grid; place-items: center; overflow: hidden; background: radial-gradient(circle at 30% 20%, hsl(var(--h) 70% 50% / 0.9), transparent 60%), linear-gradient(135deg, hsl(var(--h) 55% 30%), hsl(calc(var(--h) + 60) 55% 18%)); }
  .cover::after { content: ""; position: absolute; inset: 0; background-image: linear-gradient(rgba(255,255,255,0.06) 1px, transparent 1px), linear-gradient(90deg, rgba(255,255,255,0.06) 1px, transparent 1px); background-size: 16px 16px; opacity: 0.6; }
  .loader { position: absolute; top: 10px; left: 10px; z-index: 1; background: rgba(0, 0, 0, 0.45); border-color: rgba(255, 255, 255, 0.15); color: white; backdrop-filter: blur(8px); }
  .info { padding: 12px 14px 14px; display: grid; grid-template-columns: minmax(0, 1fr); gap: 4px; min-width: 0; }
  .title { gap: 6px; align-items: flex-start; }
  .title h3 { flex: 1; min-width: 0; overflow-wrap: anywhere; line-height: 1.3; }
  .info > .dim { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .small { font-size: 12px; }
  .foot { margin-top: 8px; }
  .menu-wrap { position: relative; }
  .menu { position: absolute; right: 0; top: 34px; z-index: 20; width: 200px; padding: 6px; border-radius: 12px; background: rgba(22, 29, 54, 0.98); border: 1px solid var(--border-strong); box-shadow: var(--shadow); }
  .menu button { display: flex; align-items: center; gap: 10px; width: 100%; height: 34px; padding: 0 10px; border: 0; border-radius: 8px; background: transparent; color: var(--text-2); font: 600 13px var(--font); cursor: pointer; text-align: left; }
  .menu button:hover { background: var(--surface-2); color: var(--text); }
  .menu .red:hover { background: rgba(255, 91, 122, 0.15); color: #ffb3c1; }
  .inst.live { border-color: rgba(61, 220, 151, 0.45); box-shadow: 0 0 0 1px rgba(61, 220, 151, 0.25), 0 12px 40px rgba(61, 220, 151, 0.12); }
</style>
