<script lang="ts">
  // Installed plugins on a server (this PC or a Planet Nation panel server) + the plugin browser.
  import { app } from "../lib/app.svelte";
  import { bytes } from "../lib/format";
  import { listInstalled, removeInstalled, toggleInstalled, type InstalledPlugin, type Platform, type PluginTarget } from "../lib/plugins";
  import Icon from "./Icon.svelte";
  import PluginBrowser from "./PluginBrowser.svelte";

  let { target, platform, mc, onfolder }: { target: PluginTarget; platform: Platform; mc: string; onfolder?: () => void } = $props();

  let list = $state<InstalledPlugin[] | null>(null);
  let browsing = $state(false);
  let error = $state("");

  async function load() {
    error = "";
    try {
      list = await listInstalled(target);
    } catch (e) {
      error = String(e);
      list = [];
    }
  }
  $effect(() => {
    void target.id;
    list = null;
    load();
  });

  async function toggle(p: InstalledPlugin) {
    try {
      await toggleInstalled(target, p.file, !p.enabled);
      await load();
    } catch (e) {
      app.error(e);
    }
  }
  async function remove(p: InstalledPlugin) {
    try {
      await removeInstalled(target, p.file);
      app.toast(`Removed ${p.file}`, "success");
      await load();
    } catch (e) {
      app.error(e);
    }
  }
  const pretty = (f: string) => f.replace(/\.disabled$/i, "").replace(/\.jar$/i, "");
</script>

<div class="row" style="margin-bottom:10px;gap:8px;flex-wrap:wrap">
  <span class="dim small">{list ? `${list.length} plugin${list.length === 1 ? "" : "s"}` : "Loading…"} · changes apply after a restart</span>
  <span class="spacer"></span>
  {#if onfolder}<button class="btn sm" onclick={onfolder}><Icon name="folder" size={14} /> Folder</button>{/if}
  <button class="btn sm ghost icon" aria-label="Refresh" onclick={load}><Icon name="refresh" size={14} /></button>
  <button class="btn primary sm" onclick={() => (browsing = true)}><Icon name="download" size={14} /> Get plugins</button>
</div>

<div class="plist">
  {#if list === null}
    {#each Array(3) as _}<div class="skeleton" style="height:44px;border-radius:9px"></div>{/each}
  {:else if error}
    <div class="dim" style="padding:14px">{error}</div>
  {:else}
    {#each list as p (p.file)}
      <div class="prow" class:off={!p.enabled}>
        <Icon name="layers" size={15} />
        <div style="flex:1;min-width:0"><div class="clamp-1">{pretty(p.file)}</div><div class="dim small">{bytes(p.size)}{p.enabled ? "" : " · disabled"}</div></div>
        <label class="switch" title={p.enabled ? "Disable" : "Enable"}><input type="checkbox" checked={p.enabled} onchange={() => toggle(p)} /><span></span></label>
        <button class="btn ghost sm icon" aria-label="Remove {p.file}" onclick={() => remove(p)}><Icon name="trash" size={14} /></button>
      </div>
    {:else}
      <div class="empty-p">
        <Icon name="layers" size={26} />
        <div>No plugins yet.</div>
        <button class="btn primary sm" onclick={() => (browsing = true)}><Icon name="download" size={14} /> Browse Modrinth & Planet Nation</button>
      </div>
    {/each}
  {/if}
</div>

{#if browsing}
  <PluginBrowser {target} {platform} {mc} installed={list?.map((p) => p.file) ?? []} onclose={() => (browsing = false)} onchanged={load} />
{/if}

<style>
  .small { font-size: 12px; }
  .plist { display: grid; gap: 4px; max-height: 380px; overflow-y: auto; }
  .prow { display: flex; align-items: center; gap: 10px; padding: 6px 8px 6px 12px; min-height: 44px; border-radius: 9px; background: var(--surface); border: 1px solid transparent; }
  .prow:hover { border-color: var(--border); }
  .prow.off { opacity: 0.55; }
  .empty-p { display: grid; justify-items: center; gap: 10px; padding: 28px; color: var(--text-3); border-radius: 12px; border: 1px dashed var(--border); }
  .switch { position: relative; width: 34px; height: 20px; flex: none; cursor: pointer; }
  .switch input { opacity: 0; width: 0; height: 0; position: absolute; }
  .switch span { position: absolute; inset: 0; border-radius: 20px; background: rgba(255, 255, 255, 0.12); transition: background 0.2s; }
  .switch span::after { content: ""; position: absolute; top: 3px; left: 3px; width: 14px; height: 14px; border-radius: 50%; background: white; transition: transform 0.2s var(--ease); }
  .switch input:checked + span { background: var(--accent); }
  .switch input:checked + span::after { transform: translateX(14px); }
</style>
