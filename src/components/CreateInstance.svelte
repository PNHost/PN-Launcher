<script lang="ts">
  import { untrack } from "svelte";
  import { api, type Instance, type LoaderVersion } from "../lib/bridge";
  import { ensureFabricApi } from "../lib/fixmods";
  import { app } from "../lib/app.svelte";
  import Modal from "./Modal.svelte";
  import Icon from "./Icon.svelte";

  let { onclose, oncreated, preset = {} }: {
    onclose: () => void;
    oncreated?: (i: Instance) => void;
    preset?: { name?: string; version?: string; loader?: string };
  } = $props();

  const TYPES = [
    { id: "release", label: "Releases" },
    { id: "snapshot", label: "Snapshots" },
    { id: "old_beta", label: "Beta" },
    { id: "old_alpha", label: "Alpha" },
    { id: "experiment", label: "Experiments" },
  ];
  const LOADERS = [
    { id: "", label: "Vanilla" },
    { id: "fabric", label: "Fabric" },
    { id: "quilt", label: "Quilt" },
    { id: "forge", label: "Forge" },
    { id: "neoforge", label: "NeoForge" },
  ];

  const initial = untrack(() => preset); // presets only seed the form
  let name = $state(initial.name ?? "");
  let nameTouched = $state(!!initial.name);
  let type = $state("release");
  let filter = $state("");
  let version = $state(initial.version ?? "");
  let loader = $state(initial.loader ?? "");
  let loaderVersions = $state<LoaderVersion[]>([]);
  let loaderVersion = $state("");
  let loadingLoader = $state(false);
  let creating = $state(false);

  $effect(() => {
    app.loadVersions().then((v) => {
      if (!version) version = v.find((x) => x.type === "release")?.version ?? "";
    });
  });

  const list = $derived(
    app.versions.filter((v) =>
      filter ? v.version.toLowerCase().includes(filter.toLowerCase()) : v.type === type || (type === "snapshot" && v.type === "old_snapshot"),
    ),
  );

  // Auto-name until the user types their own.
  $effect(() => {
    if (!nameTouched && version) {
      const l = LOADERS.find((x) => x.id === loader)?.label;
      name = loader ? `${l} ${version}` : `Minecraft ${version}`;
    }
  });

  // Load loader versions for the selected Minecraft version.
  $effect(() => {
    const l = loader, v = version;
    loaderVersions = [];
    loaderVersion = "";
    if (!l || !v) return;
    loadingLoader = true;
    api
      .loaderVersions(l, v)
      .then((lv) => {
        if (l !== loader || v !== version) return;
        loaderVersions = lv;
        loaderVersion = (lv.find((x) => x.recommended) ?? lv[0])?.version ?? "";
      })
      .catch((e) => app.error(e))
      .finally(() => (loadingLoader = false));
  });

  /** Fabric and Quilt mods almost always need Fabric API — add the right build by default. */
  let addFabricApi = $state(true);

  async function create() {
    creating = true;
    try {
      const inst = await api.createInstance({ name, mc_version: version, loader: loader || null, loader_version: loader ? loaderVersion : null });
      app.toast(`Created ${inst.name}`, "success");
      if (addFabricApi && (loader === "fabric" || loader === "quilt")) {
        ensureFabricApi(inst, [])
          .then((m) => m && app.toast(m, "success"))
          .catch(() => app.toast(`Couldn't add Fabric API for ${version} yet — it's added when a mod needs it.`, "info"));
      }
      await app.refreshInstances();
      oncreated?.(inst);
      onclose();
    } catch (e) {
      app.error(e);
    } finally {
      creating = false;
    }
  }
  const canCreate = $derived(!!name.trim() && !!version && (!loader || !!loaderVersion) && !creating);
</script>

<Modal title="New instance" {onclose} width={640}>
  <div class="col" style="gap:18px">
    <label class="field">Name
      <input class="input" bind:value={name} oninput={() => (nameTouched = true)} maxlength="100" />
    </label>

    <div class="field-like">
      <div class="row lbl"><span>Minecraft version</span><span class="spacer"></span><span class="chip accent">{version || "—"}</span></div>
      <div class="row" style="flex-wrap:wrap">
        <div class="seg">
          {#each TYPES as t}<button class:on={type === t.id && !filter} onclick={() => { type = t.id; filter = ""; }}>{t.label}</button>{/each}
        </div>
        <div class="search">
          <Icon name="search" size={15} />
          <input class="input" placeholder="Find a version" bind:value={filter} />
        </div>
      </div>
      <div class="versions">
        {#if !app.versions.length}
          {#each Array(12) as _}<div class="skeleton" style="height:34px;border-radius:9px"></div>{/each}
        {:else}
          {#each list as v (v.version)}
            <button class="ver" class:on={v.version === version} onclick={() => (version = v.version)}>
              {v.version}
              {#if v.recommended}<span class="star"><Icon name="star" size={11} fill /></span>{/if}
            </button>
          {:else}
            <div class="dim" style="grid-column:1/-1;padding:12px">No versions match.</div>
          {/each}
        {/if}
      </div>
    </div>

    <div class="field-like">
      <div class="row lbl"><span>Mod loader</span></div>
      <div class="row" style="flex-wrap:wrap">
        <div class="seg">
          {#each LOADERS as l}<button class:on={loader === l.id} onclick={() => (loader = l.id)}>{l.label}</button>{/each}
        </div>
        {#if loader}
          <div style="flex:1;min-width:180px">
            {#if loadingLoader}
              <div class="row dim"><div class="spin"></div> Loading versions…</div>
            {:else if loaderVersions.length}
              <select class="input" bind:value={loaderVersion}>
                {#each loaderVersions as lv}<option value={lv.version}>{lv.version}{lv.recommended ? " (recommended)" : ""}</option>{/each}
              </select>
            {:else}
              <div class="chip red">Not available for {version}</div>
            {/if}
          </div>
        {/if}
      </div>
    </div>
  </div>

  {#snippet footer()}
    {#if loader === "fabric" || loader === "quilt"}
      <label class="fapi"><input type="checkbox" bind:checked={addFabricApi} /> Add Fabric API for {version || "this version"}</label>
      <span class="spacer"></span>
    {/if}
    <button class="btn ghost" onclick={onclose}>Cancel</button>
    <button class="btn primary" disabled={!canCreate} onclick={create}>
      {#if creating}<div class="spin"></div>{:else}<Icon name="plus" size={16} />{/if} Create instance
    </button>
  {/snippet}
</Modal>

<style>
  .fapi { display: inline-flex; align-items: center; gap: 7px; font-size: 12.5px; color: var(--text-2); cursor: pointer; margin-right: auto; }
  .fapi input { accent-color: var(--accent); }
  .field-like { display: grid; gap: 10px; }
  .lbl { font-size: 12px; font-weight: 600; color: var(--text-2); text-transform: uppercase; letter-spacing: 0.06em; }
  .search { position: relative; flex: 1; min-width: 160px; }
  .search :global(svg) { position: absolute; left: 12px; top: 11px; color: var(--text-3); }
  .search input { padding-left: 34px; }
  .versions { display: grid; grid-template-columns: repeat(auto-fill, minmax(104px, 1fr)); gap: 6px; max-height: 220px; overflow-y: auto; padding: 2px; }
  .ver { height: 34px; border-radius: 9px; border: 1px solid var(--border); background: var(--surface); color: var(--text-2); font: 600 12.5px var(--font); cursor: pointer; transition: all 0.18s var(--ease); display: flex; align-items: center; justify-content: center; gap: 5px; }
  .ver:hover { color: var(--text); border-color: var(--border-strong); transform: translateY(-1px); }
  .ver.on { background: var(--grad); color: white; border-color: transparent; box-shadow: 0 4px 16px rgba(91, 140, 255, 0.4); }
  .star { color: var(--amber); display: flex; }
  .ver.on .star { color: white; }
</style>
