<script lang="ts">
  import { fly, fade } from "svelte/transition";
  import { app } from "../lib/app.svelte";
  import { api, openUrl, type Instance } from "../lib/bridge";
  import { listContent, getContent, LOADERS, RP_CATEGORIES, RP_RESOLUTIONS, type ContentItem, type ContentKind } from "../lib/pn";
  import { compact, markdown, bytes, LOADER_LABEL } from "../lib/format";
  import Icon from "../components/Icon.svelte";
  import Modal from "../components/Modal.svelte";
  import InstancePicker from "../components/InstancePicker.svelte";

  const KINDS: { id: ContentKind; label: string; icon: string }[] = [
    { id: "modpacks", label: "Modpacks", icon: "layers" },
    { id: "mods", label: "Mods", icon: "sparkles" },
    { id: "shaders", label: "Shaders", icon: "sparkles" },
    { id: "resourcepacks", label: "Resource Packs", icon: "image" },
  ];

  let q = $state("");
  let version = $state("");
  let loader = $state("");
  let category = $state("");
  let resolution = $state("");
  let items = $state<ContentItem[]>([]);
  let total = $state(0);
  let loading = $state(false);
  let failed = $state(false);
  let detail = $state<ContentItem | null>(null);
  let galleryIdx = $state(0);
  let picking = $state<ContentItem | null>(null);
  let installing = $state<string | null>(null);

  const target = $derived(app.instances.find((i) => i.id === app.targetInstance) ?? null);
  const releases = $derived(app.versions.filter((v) => v.type === "release").slice(0, 60));
  app.loadVersions();
  if (!app.instances.length) app.refreshInstances();

  // Preselect filters from the target instance.
  $effect(() => {
    if (target && app.browseKind !== "modpacks" && app.browseKind !== "resourcepacks") {
      version = target.mc_version ?? "";
      if (app.browseKind === "mods") loader = target.loader ?? "";
    }
  });

  let timer: ReturnType<typeof setTimeout>;
  let seq = 0;
  async function load(reset = true) {
    const my = ++seq;
    loading = true;
    failed = false;
    try {
      const kind = app.browseKind;
      const r = await listContent(kind, {
        q: q || undefined,
        version: version || undefined,
        loader: kind !== "resourcepacks" ? loader || undefined : undefined,
        category: kind === "resourcepacks" ? category || undefined : undefined,
        resolution: kind === "resourcepacks" ? resolution || undefined : undefined,
        limit: 24,
        offset: reset ? 0 : items.length,
      });
      if (my !== seq) return;
      items = reset ? r.items : [...items, ...r.items];
      total = r.total;
    } catch (e) {
      if (my === seq) { failed = true; if (reset) items = []; }
    } finally {
      if (my === seq) loading = false;
    }
  }
  $effect(() => {
    app.browseKind; q; version; loader; category; resolution;
    clearTimeout(timer);
    timer = setTimeout(() => load(true), q ? 300 : 0);
  });

  function setKind(k: ContentKind) {
    app.browseKind = k;
    loader = "";
    category = "";
    resolution = "";
  }

  async function open(it: ContentItem) {
    detail = it;
    galleryIdx = 0;
    try {
      const full = await getContent(app.browseKind, it.id);
      if (detail?.id === it.id) detail = { ...it, ...full };
    } catch {}
  }

  const folder: Record<ContentKind, string> = { modpacks: "", mods: "mods", shaders: "shaderpacks", resourcepacks: "resourcepacks" };

  async function install(it: ContentItem, inst?: Instance) {
    if (!it.download_url) {
      if (it.page_url) openUrl(it.page_url);
      return;
    }
    installing = it.id;
    try {
      if (app.browseKind === "modpacks") {
        const r = await api.installModpack(it.download_url, it.title);
        if (r.handed_to_prism) app.toast("This modpack format is installed by Prism — follow the import window.", "info");
        else app.toast(`${it.title} is ready to play!`, "success", r.instance ? { label: "Play", run: () => app.launch(r.instance!) } : undefined);
        app.refreshInstances();
      } else if (inst) {
        const file = await api.installContent(inst.id, folder[app.browseKind], it.download_url, it.title);
        app.toast(`Installed ${file} into ${inst.name}`, "success");
      }
    } catch (e) {
      app.error(e);
    } finally {
      installing = null;
    }
  }

  function startInstall(it: ContentItem) {
    if (app.browseKind === "modpacks") return install(it);
    if (target) return install(it, target);
    picking = it;
  }

  const loaderOptions = $derived(LOADERS[app.browseKind]);
  const compatVersions = $derived(picking?.game_versions ?? []);
  const compatLoaders = $derived(app.browseKind === "mods" ? (picking?.loaders ?? []) : []);
</script>

<div class="page">
  <div class="page-head">
    <div>
      <h1>Browse</h1>
      <p class="muted">Content uploaded to Planet Nation by its creators — installed straight into your instances.</p>
    </div>
  </div>

  <div class="kinds">
    {#each KINDS as k}
      <button class="kind" class:on={app.browseKind === k.id} onclick={() => setKind(k.id)}>
        <Icon name={k.icon} size={16} /> {k.label}
      </button>
    {/each}
  </div>

  {#if target && app.browseKind !== "modpacks"}
    <div class="target" in:fly={{ y: -8, duration: 300 }}>
      <Icon name="instances" size={16} /> Installing into <b>{target.name}</b> <span class="dim">({target.mc_version}{target.loader ? ` · ${LOADER_LABEL[target.loader]}` : ""})</span>
      <span class="spacer"></span>
      <button class="btn ghost sm" onclick={() => (app.targetInstance = null)}>Choose per item</button>
    </div>
  {/if}

  <div class="filters">
    <div class="search">
      <Icon name="search" size={15} />
      <input class="input" placeholder="Search {KINDS.find((k) => k.id === app.browseKind)?.label.toLowerCase()}" bind:value={q} />
    </div>
    <select class="input" bind:value={version} style="width:150px">
      <option value="">All versions</option>
      {#each releases as v}<option value={v.version}>{v.version}</option>{/each}
    </select>
    {#if loaderOptions.length}
      <select class="input" bind:value={loader} style="width:150px">
        <option value="">All loaders</option>
        {#each loaderOptions as l}<option value={l}>{LOADER_LABEL[l] ?? l}</option>{/each}
      </select>
    {/if}
    {#if app.browseKind === "resourcepacks"}
      <select class="input" bind:value={category} style="width:150px">
        <option value="">All styles</option>
        {#each RP_CATEGORIES as c}<option value={c}>{c}</option>{/each}
      </select>
      <select class="input" bind:value={resolution} style="width:120px">
        <option value="">Any res.</option>
        {#each RP_RESOLUTIONS as r}<option value={r}>{r}</option>{/each}
      </select>
    {/if}
    <span class="dim count">{loading ? "Loading…" : `${compact(total)} results`}</span>
  </div>

  {#if failed && !items.length}
    <div class="empty"><div class="big">🛰️</div><h2>Couldn't reach Planet Nation</h2><button class="btn" onclick={() => load(true)}><Icon name="refresh" size={15} /> Try again</button></div>
  {:else if !items.length && loading}
    <div class="grid cgrid">{#each Array(8) as _}<div class="skeleton" style="height:230px"></div>{/each}</div>
  {:else if !items.length}
    <div class="empty" in:fade><div class="big">🔭</div><h2>Nothing found</h2><p>Try a different search or remove a filter.</p></div>
  {:else}
    {#key app.browseKind}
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
                {#each (it.loaders ?? it.categories ?? []).slice(0, 2) as l}<span class="chip accent">{LOADER_LABEL[l] ?? l}</span>{/each}
                {#if it.resolution}<span class="chip">{it.resolution}</span>{/if}
                {#if it.game_versions?.length}<span class="chip">{it.game_versions[0]}{it.game_versions.length > 1 ? ` +${it.game_versions.length - 1}` : ""}</span>{/if}
              </div>
            </button>
            <div class="cfoot">
              <span class="dim small row" style="gap:5px"><Icon name="download" size={13} />{compact(it.download_count)}</span>
              <span class="spacer"></span>
              <button class="btn primary sm" disabled={installing === it.id} onclick={() => startInstall(it)}>
                {#if installing === it.id}<div class="spin" style="width:14px;height:14px"></div>{:else}<Icon name="download" size={14} />{/if}
                {app.browseKind === "modpacks" ? "Install" : "Add"}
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
</div>

{#if detail}
  {@const d = detail}
  <Modal title={d.title} width={780} onclose={() => (detail = null)}>
    <div class="dhead">
      <img src={d.icon_url || "/logo.png"} alt="" />
      <div style="flex:1;min-width:0">
        <div class="muted">by {d.author}</div>
        <div class="tags" style="margin-top:8px">
          {#each d.loaders ?? d.categories ?? [] as l}<span class="chip accent">{LOADER_LABEL[l] ?? l}</span>{/each}
          {#each (d.game_versions ?? []).slice(0, 6) as v}<span class="chip">{v}</span>{/each}
          {#if d.size_bytes}<span class="chip">{bytes(d.size_bytes)}</span>{/if}
        </div>
      </div>
      <div class="col" style="gap:8px">
        <button class="btn primary" disabled={installing === d.id} onclick={() => startInstall(d)}>
          {#if installing === d.id}<div class="spin"></div>{:else}<Icon name="download" size={16} />{/if}
          {app.browseKind === "modpacks" ? "Install modpack" : "Add to instance"}
        </button>
        {#if d.page_url}<button class="btn sm" onclick={() => openUrl(d.page_url!)}><Icon name="external" size={14} /> View on Planet Nation</button>{/if}
      </div>
    </div>
    {#if d.gallery?.length}
      <div class="gallery">
        {#key galleryIdx}<img src={d.gallery[galleryIdx]} alt="" in:fade={{ duration: 250 }} />{/key}
        {#if d.gallery.length > 1}
          <button class="gnav l" aria-label="Previous" onclick={() => (galleryIdx = (galleryIdx - 1 + d.gallery!.length) % d.gallery!.length)}><Icon name="left" /></button>
          <button class="gnav r" aria-label="Next" onclick={() => (galleryIdx = (galleryIdx + 1) % d.gallery!.length)}><Icon name="right" /></button>
          <div class="gdots">{#each d.gallery as _, i}<span class:on={i === galleryIdx}></span>{/each}</div>
        {/if}
      </div>
    {/if}
    <div class="prose" style="margin-top:14px">
      {#if d.description}{@html markdown(d.description)}{:else}<p>{d.short_description}</p>{/if}
    </div>
  </Modal>
{/if}

{#if picking}
  {@const p = picking}
  <InstancePicker
    title="Add {p.title}"
    subtitle="Pick the instance to install it into."
    versions={compatVersions}
    loaders={compatLoaders}
    createPreset={{ version: compatVersions[0], loader: compatLoaders.find((l) => ["fabric", "quilt", "forge", "neoforge"].includes(l)) }}
    onclose={() => (picking = null)}
    onpick={(inst) => { picking = null; install(p, inst); }}
  />
{/if}

<style>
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
  .cbody { flex: 1; padding: 14px 14px 10px; border: 0; background: none; color: var(--text); text-align: left; cursor: pointer; font: inherit; display: flex; flex-direction: column; gap: 10px; }
  .ctop { display: flex; gap: 12px; align-items: center; }
  .ctop img { width: 52px; height: 52px; border-radius: 12px; object-fit: cover; flex: none; background: rgba(0, 0, 0, 0.3); transition: transform 0.4s var(--ease); }
  .citem:hover .ctop img { transform: scale(1.08) rotate(-3deg); }
  .desc { min-height: 36px; line-height: 1.45; }
  .small { font-size: 12px; }
  .tags { display: flex; flex-wrap: wrap; gap: 6px; }
  .cfoot { display: flex; align-items: center; padding: 10px 14px 12px; border-top: 1px solid var(--border); }
  .dhead { display: flex; gap: 16px; align-items: flex-start; }
  .dhead > img { width: 76px; height: 76px; border-radius: 16px; object-fit: cover; flex: none; }
  .gallery { position: relative; margin-top: 16px; border-radius: 14px; overflow: hidden; background: rgba(0, 0, 0, 0.35); aspect-ratio: 16/9; display: grid; }
  .gallery img { grid-area: 1/1; width: 100%; height: 100%; object-fit: cover; }
  .gnav { position: absolute; top: 50%; transform: translateY(-50%); width: 38px; height: 38px; border-radius: 50%; border: 0; background: rgba(0, 0, 0, 0.5); color: white; display: grid; place-items: center; cursor: pointer; backdrop-filter: blur(8px); }
  .gnav.l { left: 10px; } .gnav.r { right: 10px; }
  .gdots { position: absolute; bottom: 10px; left: 0; right: 0; display: flex; justify-content: center; gap: 6px; }
  .gdots span { width: 7px; height: 7px; border-radius: 50%; background: rgba(255, 255, 255, 0.4); transition: all 0.3s; }
  .gdots span.on { width: 20px; border-radius: 4px; background: white; }
</style>
