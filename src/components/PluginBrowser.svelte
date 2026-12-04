<script lang="ts">
  // Search Planet Nation and Modrinth plugins and install them into a server.
  import { untrack } from "svelte";
  import { app } from "../lib/app.svelte";
  import { openUrl } from "../lib/bridge";
  import { compact } from "../lib/format";
  import { PLATFORMS, searchPlugins, resolvePlugin, installPluginFile, type Platform, type PluginHit, type PluginSource, type PluginTarget } from "../lib/plugins";
  import Modal from "./Modal.svelte";
  import Icon from "./Icon.svelte";

  let { target, platform: startPlatform, mc: startMc, installed = [], onclose, onchanged }: {
    target: PluginTarget;
    platform: Platform;
    mc: string;
    installed?: string[];
    onclose: () => void;
    onchanged: () => void;
  } = $props();

  const init = untrack(() => ({ platform: startPlatform, mc: startMc }));
  let source = $state<PluginSource>("modrinth");
  let platform = $state<Platform>(init.platform);
  let mc = $state(init.mc);
  let q = $state("");
  let hits = $state<PluginHit[] | null>(null);
  let total = $state(0);
  let offset = $state(0);
  let error = $state("");
  let busy = $state<Record<string, "installing" | "done">>({});
  let timer: ReturnType<typeof setTimeout>;
  let seq = 0;

  async function search(reset = true) {
    const my = ++seq;
    if (reset) { offset = 0; hits = null; }
    error = "";
    try {
      const r = await searchPlugins(source, q.trim(), platform, mc.trim(), offset);
      if (my !== seq) return;
      hits = reset ? r.hits : [...(hits ?? []), ...r.hits];
      total = r.total;
    } catch (e) {
      if (my !== seq) return;
      error = String(e);
      hits = [];
    }
  }

  $effect(() => {
    void source; void platform; void mc; void q;
    clearTimeout(timer);
    timer = setTimeout(() => untrack(() => search()), 300);
  });

  async function install(h: PluginHit) {
    busy[h.id] = "installing";
    try {
      const { files, missing } = await resolvePlugin(h, platform, mc.trim(), installed);
      for (const f of files) {
        await installPluginFile(target, f);
        installed = [...installed, f.filename];
      }
      busy[h.id] = "done";
      const extra = files.length > 1 ? ` with ${files.slice(1).map((f) => f.title).join(", ")}` : "";
      app.toast(`Installed ${h.title}${extra} on ${target.name}. Restart the server to load it.`, "success");
      if (missing.length) app.toast(`${h.title} also needs ${missing.join(", ")}, which has no ${platform} build for ${mc}.`, "error");
      onchanged();
    } catch (e) {
      delete busy[h.id];
      app.error(e);
    }
  }
</script>

<Modal title="Get plugins for {target.name}" {onclose} width={760}>
  <div class="col" style="gap:12px">
    <div class="row" style="gap:8px;flex-wrap:wrap">
      <div class="seg">
        <button class:on={source === "modrinth"} onclick={() => (source = "modrinth")}>Modrinth</button>
        <button class:on={source === "planetnation"} onclick={() => (source = "planetnation")}>Planet Nation</button>
      </div>
      <div class="search">
        <Icon name="search" size={15} />
        <input class="input" placeholder="Search plugins" bind:value={q} />
      </div>
      <select class="input" style="width:110px" bind:value={platform} aria-label="Server software">
        {#each PLATFORMS as p}<option value={p.id}>{p.label}</option>{/each}
      </select>
      <input class="input" style="width:100px" placeholder="Any version" bind:value={mc} aria-label="Minecraft version" />
    </div>

    <div class="results">
      {#if hits === null}
        {#each Array(5) as _}<div class="skeleton" style="height:72px;border-radius:12px"></div>{/each}
      {:else if error}
        <div class="dim" style="padding:16px">{error}</div>
      {:else}
        {#each hits as h (h.source + h.id)}
          {@const b = busy[h.id]}
          <div class="hit">
            {#if h.icon}<img src={h.icon} alt="" loading="lazy" />{:else}<div class="ph"><Icon name="layers" size={20} /></div>{/if}
            <div class="info">
              <div class="row" style="gap:8px"><b class="clamp-1">{h.title}</b>{#if h.author}<span class="dim small">by {h.author}</span>{/if}</div>
              <div class="dim small clamp-2">{h.description ?? ""}</div>
              <div class="row tags">
                {#each h.platforms.slice(0, 4) as p}<span class="chip">{p}</span>{/each}
                {#if h.downloads != null}<span class="dim small"><Icon name="download" size={11} /> {compact(h.downloads)}</span>{/if}
              </div>
            </div>
            <div class="acts">
              <button class="btn ghost sm icon" aria-label="Open page" onclick={() => openUrl(h.page_url)}><Icon name="external" size={14} /></button>
              <button class="btn sm" class:primary={!b} disabled={!!b} onclick={() => install(h)}>
                {#if b === "installing"}<div class="spin"></div> Installing{:else if b === "done"}<Icon name="check" size={14} /> Installed{:else}<Icon name="download" size={14} /> Install{/if}
              </button>
            </div>
          </div>
        {:else}
          <div class="dim" style="padding:16px">No {source === "planetnation" ? "Planet Nation" : "Modrinth"} plugins match{mc ? ` Minecraft ${mc}` : ""}.{mc ? " Try clearing the version." : ""}</div>
        {/each}
        {#if source === "modrinth" && hits.length < total}
          <button class="btn ghost" onclick={() => { offset = hits!.length; search(false); }}>Load more</button>
        {/if}
      {/if}
    </div>
  </div>
  {#snippet footer()}
    <span class="dim small" style="margin-right:auto">Plugins load after a server restart.</span>
    <button class="btn" onclick={onclose}>Done</button>
  {/snippet}
</Modal>

<style>
  .search { position: relative; flex: 1; min-width: 180px; }
  .search :global(svg) { position: absolute; left: 12px; top: 11px; color: var(--text-3); }
  .search input { padding-left: 34px; }
  .results { display: grid; grid-template-columns: minmax(0, 1fr); gap: 8px; overflow-x: hidden; max-height: 460px; overflow-y: auto; padding: 2px; }
  .hit { display: flex; gap: 12px; align-items: center; padding: 10px 12px; border-radius: 12px; background: var(--surface); border: 1px solid transparent; }
  .hit:hover { border-color: var(--border); }
  .hit img, .ph { width: 48px; height: 48px; border-radius: 10px; flex: none; object-fit: cover; background: rgba(255, 255, 255, 0.05); display: grid; place-items: center; color: var(--text-3); }
  .info { flex: 1; min-width: 0; display: grid; gap: 4px; }
  .tags { gap: 6px; flex-wrap: wrap; }
  .tags .chip { height: 20px; font-size: 10.5px; padding: 0 7px; }
  .acts { flex: none; display: flex; gap: 6px; align-items: center; }
  .small { font-size: 12px; }
</style>
