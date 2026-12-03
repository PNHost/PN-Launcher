<script lang="ts">
  // Per-instance settings that used to need Prism: memory, Java arguments, window, version & loader.
  import { untrack } from "svelte";
  import { app } from "../lib/app.svelte";
  import { api, type Instance, type InstanceSettings, type LoaderVersion } from "../lib/bridge";
  import { LOADER_LABEL } from "../lib/format";
  import { ensureFabricApi } from "../lib/fixmods";
  import Icon from "./Icon.svelte";

  let { inst, onchanged }: { inst: Instance; onchanged: () => void } = $props();

  let s = $state<InstanceSettings | null>(null);
  let systemMem = $state(16384);
  let saving = $state(false);
  const running = $derived(app.games[inst.id] === "running");

  // version / loader
  const start = untrack(() => ({ mc: inst.mc_version ?? "", loader: inst.loader ?? "", lv: inst.loader_version ?? "" }));
  let mc = $state(start.mc);
  let loader = $state(start.loader);
  let loaderVersions = $state<LoaderVersion[]>([]);
  let loaderVersion = $state(start.lv);
  let lvLoading = $state(false);
  let changing = $state(false);

  $effect(() => {
    api.instanceSettings(inst.id).then((v) => (s = v)).catch((e) => app.error(e));
    api.globalSettings().then((g) => (systemMem = g.system_mem || 16384)).catch(() => {});
    app.loadVersions();
  });

  $effect(() => {
    const l = loader, v = mc;
    if (!l || !v) { loaderVersions = []; return; }
    lvLoading = true;
    api.loaderVersions(l, v).then((lv) => {
      if (l !== loader || v !== mc) return;
      loaderVersions = lv;
      if (!lv.find((x) => x.version === loaderVersion)) loaderVersion = (lv.find((x) => x.recommended) ?? lv[0])?.version ?? "";
    }).catch(() => (loaderVersions = [])).finally(() => (lvLoading = false));
  });

  async function save() {
    if (!s) return;
    saving = true;
    try {
      await api.saveInstanceSettings(inst.id, s);
      app.toast("Settings saved", "success");
    } catch (e) {
      app.error(e);
    } finally {
      saving = false;
    }
  }

  async function changeVersion() {
    changing = true;
    try {
      await api.changeVersion(inst.id, mc, loader || null, loader ? loaderVersion : null);
      app.toast(`Now Minecraft ${mc}${loader ? ` with ${LOADER_LABEL[loader]}` : ""}. It downloads on next Play.`, "success");
      await app.refreshInstances();
      // Fabric API is tied to one Minecraft version — swap it for the matching build.
      const updated = app.instances.find((i) => i.id === inst.id);
      if (updated) {
        try {
          const m = await ensureFabricApi(updated);
          if (m) app.toast(m, "success");
        } catch {}
      }
      onchanged();
    } catch (e) {
      app.error(e);
    } finally {
      changing = false;
    }
  }

  const releases = $derived(app.versions.filter((v) => v.type === "release"));
  const versionChanged = $derived(mc !== (inst.mc_version ?? "") || loader !== (inst.loader ?? "") || (!!loader && loaderVersion !== (inst.loader_version ?? "")));
  const gb = (mb: number) => (mb / 1024).toFixed(mb % 1024 ? 1 : 0);
  const maxSlider = $derived(Math.max(2048, Math.min(systemMem - 1024, 32768)));
</script>

{#if running}<div class="note"><Icon name="key" size={14} /> Close the game to change settings.</div>{/if}

{#if !s}
  <div class="skeleton" style="height:240px"></div>
{:else}
  <div class="grid2">
    <section class="glass box">
      <div class="row"><h3>Memory</h3><span class="spacer"></span>
        <label class="tog"><input type="checkbox" bind:checked={s.override_memory} disabled={running} /> Custom for this instance</label>
      </div>
      <div class="mem" class:off={!s.override_memory}>
        <div class="big">{gb(s.max_mem)} GB</div>
        <input type="range" min="1024" max={maxSlider} step="256" bind:value={s.max_mem} disabled={!s.override_memory || running} aria-label="Maximum memory" />
        <div class="row dim small"><span>1 GB</span><span class="spacer"></span><span>{gb(maxSlider)} GB</span></div>
        <label class="field" style="margin-top:8px">Minimum (MB)
          <input class="input" type="number" min="128" max={s.max_mem} step="128" bind:value={s.min_mem} disabled={!s.override_memory || running} />
        </label>
      </div>
      <p class="dim small">Your computer has {gb(systemMem)} GB. Modpacks usually want 6–8 GB; vanilla is fine with 2–4 GB.{s.override_memory ? "" : " Using the launcher default (Settings)."}</p>
    </section>

    <section class="glass box">
      <div class="row"><h3>Game window</h3><span class="spacer"></span>
        <label class="tog"><input type="checkbox" bind:checked={s.override_window} disabled={running} /> Custom</label>
      </div>
      <div class="row" class:off={!s.override_window} style="gap:10px;margin-top:10px">
        <label class="field" style="flex:1">Width<input class="input" type="number" min="320" bind:value={s.width} disabled={!s.override_window || running} /></label>
        <label class="field" style="flex:1">Height<input class="input" type="number" min="240" bind:value={s.height} disabled={!s.override_window || running} /></label>
      </div>
      <label class="tog" style="margin-top:12px" class:off={!s.override_window}><input type="checkbox" bind:checked={s.maximized} disabled={!s.override_window || running} /> Start maximized</label>

      <div class="row" style="margin-top:18px"><h3>Java arguments</h3><span class="spacer"></span>
        <label class="tog"><input type="checkbox" bind:checked={s.override_java_args} disabled={running} /> Custom</label>
      </div>
      <textarea class="input mono args" rows="3" placeholder="-XX:+UseG1GC" bind:value={s.jvm_args} disabled={!s.override_java_args || running}></textarea>
    </section>
  </div>
  <div class="row" style="justify-content:flex-end;margin-top:12px">
    <button class="btn primary" disabled={saving || running} onclick={save}>{#if saving}<div class="spin"></div>{:else}<Icon name="check" size={15} />{/if} Save settings</button>
  </div>

  <section class="glass box" style="margin-top:16px">
    <h3>Minecraft version & mod loader</h3>
    <p class="dim small" style="margin:4px 0 12px">Switching versions can break worlds and mods made for the old one — back up worlds you care about first.</p>
    <div class="row" style="gap:10px;flex-wrap:wrap;align-items:flex-end">
      <label class="field" style="width:170px">Minecraft
        <select class="input" bind:value={mc} disabled={running}>
          {#if mc && !releases.find((r) => r.version === mc)}<option value={mc}>{mc}</option>{/if}
          {#each releases as v}<option value={v.version}>{v.version}</option>{/each}
        </select>
      </label>
      <label class="field" style="width:150px">Loader
        <select class="input" bind:value={loader} disabled={running}>
          <option value="">Vanilla</option>
          {#each ["fabric", "quilt", "forge", "neoforge"] as l}<option value={l}>{LOADER_LABEL[l]}</option>{/each}
        </select>
      </label>
      {#if loader}
        <label class="field" style="width:200px">Loader version
          {#if lvLoading}<div class="row dim small" style="height:38px"><div class="spin"></div></div>
          {:else if loaderVersions.length}
            <select class="input" bind:value={loaderVersion} disabled={running}>
              {#each loaderVersions as lv}<option value={lv.version}>{lv.version}{lv.recommended ? " ★" : ""}</option>{/each}
            </select>
          {:else}<span class="chip red" style="height:38px">Not for {mc}</span>{/if}
        </label>
      {/if}
      <span class="spacer"></span>
      <button class="btn" disabled={!versionChanged || changing || running || (!!loader && !loaderVersion)} onclick={changeVersion}>
        {#if changing}<div class="spin"></div>{/if} Apply version
      </button>
    </div>
  </section>
{/if}

<style>
  .note { display: flex; align-items: center; gap: 8px; padding: 9px 12px; margin-bottom: 12px; border-radius: 10px; font-size: 12.5px; background: rgba(245, 185, 66, 0.1); border: 1px solid rgba(245, 185, 66, 0.3); color: #fbd98e; }
  .grid2 { display: grid; grid-template-columns: 1fr 1fr; gap: 16px; }
  .box { padding: 18px 20px; }
  .small { font-size: 12px; }
  .tog { display: inline-flex; align-items: center; gap: 7px; font-size: 12.5px; color: var(--text-2); cursor: pointer; }
  .tog input { accent-color: var(--accent); }
  .off { opacity: 0.5; }
  .mem { margin: 12px 0; }
  .big { font-size: 30px; font-weight: 800; letter-spacing: -0.02em; margin-bottom: 6px; }
  input[type="range"] { width: 100%; accent-color: var(--accent); }
  .args { height: auto; padding: 10px 12px; margin-top: 8px; resize: vertical; font-size: 12px; }
  @media (max-width: 1100px) { .grid2 { grid-template-columns: 1fr; } }
</style>
