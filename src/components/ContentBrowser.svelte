<script lang="ts">
  // Prism-style "Download mods / resource packs / shaders" for one instance: results are filtered to
  // the instance's Minecraft version and loader, you pick a version per project, queue several, then
  // review (with required dependencies) and install them together.
  import { fly, fade, slide } from "svelte/transition";
  import { app } from "../lib/app.svelte";
  import { api, openUrl, type ContentFile, type Instance } from "../lib/bridge";
  import type { ContentKind } from "../lib/pn";
  import { untrack } from "svelte";
  import { SOURCES, bestVersion, plan, installWorldContent, WORLD_KINDS, type Item, type PlanEntry, type SourceId, type Version } from "../lib/sources";
  import { compact, bytes, ago, markdown, sanitize, LOADER_LABEL } from "../lib/format";
  import Icon from "./Icon.svelte";

  let { inst, kind, installed, onclose, ondone, world = null, initialQuery = "" }: {
    inst: Instance;
    kind: ContentKind;
    installed: ContentFile[];
    onclose: () => void;
    ondone: () => void;
    /** For datapacks: the world they go into. */
    world?: string | null;
    /** Start with this search (e.g. a missing dependency's id). */
    initialQuery?: string;
  } = $props();

  const KIND_LABEL: Record<ContentKind, string> = { mods: "mods", resourcepacks: "resource packs", shaders: "shaders", modpacks: "modpacks", maps: "maps", schematics: "schematics", datapacks: "datapacks" };
  const FOLDER: Record<ContentKind, string> = { mods: "mods", resourcepacks: "resourcepacks", shaders: "shaderpacks", modpacks: "", maps: "", schematics: "", datapacks: "" };
  const ALL_TABS: { id: SourceId; label: string; color: string }[] = [
    { id: "modrinth", label: "Modrinth", color: "#1bd96a" },
    { id: "curseforge", label: "CurseForge", color: "#f16436" },
    { id: "planetnation", label: "Planet Nation", color: "#5b8cff" },
  ];
  const TABS = untrack(() => ALL_TABS.filter((t) => SOURCES[t.id].kinds.includes(kind)));
  const worldKind = untrack(() => WORLD_KINDS.includes(kind));

  let sourceId = $state<SourceId>(untrack(() => TABS[0]?.id ?? "planetnation"));
  const source = $derived(SOURCES[sourceId]);
  let q = $state(untrack(() => initialQuery));
  let sort = $state("");
  // Maps and schematics usually work on newer Minecraft, so show every version by default.
  let anyVersion = $state(untrack(() => kind === "maps" || kind === "schematics"));
  let items = $state<Item[]>([]);
  let total = $state(0);
  let loading = $state(false);
  let failed = $state<string | null>(null);
  let focus = $state<Item | null>(null);

  /** Selection queue: key → { item, versions, chosen } */
  let picks = $state<Record<string, { item: Item; versions: Version[] | null; chosen: string | null; error?: string }>>({});
  let step = $state<"browse" | "review" | "installing">("browse");
  let entries = $state<PlanEntry[]>([]);
  let progress = $state<Record<string, "wait" | "busy" | "done" | "error">>({});
  let planning = $state(false);

  const installedKeys = $derived(new Set(installed.filter((f) => f.meta?.provider && f.meta.project_id).map((f) => `${f.meta!.provider}:${f.meta!.project_id}`)));
  const key = (it: Item) => `${it.source}:${it.id}`;
  const pickList = $derived(Object.values(picks));
  const filterLoader = $derived(kind === "mods" ? inst.loader : undefined);

  let seq = 0, timer: ReturnType<typeof setTimeout>;
  async function load(reset = true) {
    const my = ++seq;
    loading = true;
    failed = null;
    try {
      const r = await source.search(kind, {
        q: q || undefined,
        version: anyVersion ? undefined : inst.mc_version,
        loader: filterLoader && source.loaders[kind].includes(filterLoader) ? filterLoader : undefined,
        sort: sort || undefined,
        limit: 25,
        offset: reset ? 0 : items.length,
      });
      if (my !== seq) return;
      items = reset ? r.items : [...items, ...r.items];
      total = r.total;
    } catch (e) {
      if (my === seq) { failed = String((e as any)?.message ?? e); if (reset) items = []; }
    } finally {
      if (my === seq) loading = false;
    }
  }
  $effect(() => {
    sourceId; q; sort; anyVersion;
    clearTimeout(timer);
    timer = setTimeout(() => load(true), q ? 300 : 0);
  });

  async function toggle(it: Item) {
    const k = key(it);
    if (picks[k]) { delete picks[k]; return; }
    picks[k] = { item: it, versions: null, chosen: null };
    try {
      let vs = await SOURCES[it.source].versions(kind, it, inst);
      if (!vs.length && (kind === "maps" || kind === "schematics")) vs = await SOURCES[it.source].versions(kind, it, null);
      if (!picks[k]) return;
      picks[k].versions = vs;
      picks[k].chosen = bestVersion(vs)?.id ?? null;
      if (!vs.length) picks[k].error = `No version for ${inst.mc_version}${kind === "mods" && inst.loader ? ` · ${LOADER_LABEL[inst.loader]}` : ""}`;
    } catch (e) {
      if (picks[k]) { picks[k].versions = []; picks[k].error = String((e as any)?.message ?? e); }
    }
  }

  async function openDetails(it: Item) {
    focus = it;
    try {
      const d = await SOURCES[it.source].details(kind, it);
      if (focus?.id === it.id) focus = d;
    } catch {}
  }

  async function review() {
    planning = true;
    try {
      const chosen = pickList
        .filter((p) => p.versions && p.chosen)
        .map((p) => ({ item: p.item, version: p.versions!.find((v) => v.id === p.chosen)! }));
      const installedNames = Object.fromEntries(
        installed.filter((f) => f.meta?.provider && f.meta.project_id).map((f) => [`${f.meta!.provider}:${f.meta!.project_id}`, f.meta!.name ?? f.file]),
      );
      entries = await plan(kind, chosen, inst, installedKeys, installedNames);
      // Replace an older copy of the same project already in the instance.
      for (const e of entries) {
        const old = installed.find((f) => f.meta?.provider === e.item.source && f.meta?.project_id === e.item.id);
        if (old && e.meta) e.meta.replaces = old.raw;
      }
      step = "review";
    } catch (e) {
      app.error(e);
    } finally {
      planning = false;
    }
  }

  async function install() {
    step = "installing";
    progress = Object.fromEntries(entries.map((e) => [key(e.item), "wait"]));
    let ok = 0;
    for (const e of entries) {
      const k = key(e.item);
      progress[k] = "busy";
      try {
        if (worldKind) await installWorldContent(kind, e.item, e.version, inst, world);
        else await api.installContent(inst.id, FOLDER[kind], e.url, e.item.title, e.meta);
        progress[k] = "done";
        ok++;
      } catch (err) {
        progress[k] = "error";
        app.error(err);
      }
    }
    app.toast(`Installed ${ok} of ${entries.length} into ${inst.name}`, ok === entries.length ? "success" : "info");
    ondone();
    onclose();
  }

  const readyCount = $derived(pickList.filter((p) => p.chosen).length);
  const loadingCount = $derived(pickList.filter((p) => p.versions === null).length);
  const color = $derived(ALL_TABS.find((t) => t.id === sourceId)!.color);

  function key2(e: KeyboardEvent) {
    if (e.key === "Escape") focus ? (focus = null) : onclose();
  }
</script>

<svelte:window onkeydown={key2} />

<div class="backdrop" transition:fade={{ duration: 180 }} role="presentation" onclick={onclose}></div>
<div class="shell" style="--src:{color}" role="dialog" aria-modal="true" aria-label="Download {KIND_LABEL[kind]}" transition:fly={{ y: 24, duration: 320 }}>
  <header>
    <div>
      <h2>Download {KIND_LABEL[kind]}</h2>
      <p class="muted small">for <b style="color:var(--text)">{inst.name}</b>{world ? ` → world "${world}"` : ""} · Minecraft {inst.mc_version}{inst.loader && !worldKind ? ` · ${LOADER_LABEL[inst.loader]}` : ""}</p>
    </div>
    <span class="spacer"></span>
    {#if step === "browse"}
      <div class="sources">
        {#each TABS as t}
          <button class:on={sourceId === t.id} style="--c:{t.color}" onclick={() => { sourceId = t.id; sort = ""; }}><span class="sdot"></span>{t.label}</button>
        {/each}
      </div>
    {/if}
    <button class="btn ghost sm icon" aria-label="Close" onclick={onclose}><Icon name="x" size={16} /></button>
  </header>

  {#if step === "browse"}
    <div class="bar">
      <div class="search">
        <Icon name="search" size={15} />
        <input class="input" placeholder="Search {source.label}" bind:value={q} />
      </div>
      {#if source.sorts.length}
        <select class="input" bind:value={sort} style="width:140px">
          <option value="">Sort: auto</option>
          {#each source.sorts as s}<option value={s.id}>{s.label}</option>{/each}
        </select>
      {/if}
      <label class="check"><input type="checkbox" bind:checked={anyVersion} /> Show other versions</label>
      <span class="dim small">{loading ? "Loading…" : `${compact(total)} results`}</span>
    </div>

    <div class="results">
      {#if failed && !items.length}
        <div class="empty"><div class="big">🛰️</div><h3>Couldn't load {source.label}</h3><p class="dim">{failed}</p><button class="btn sm" onclick={() => load(true)}>Try again</button></div>
      {:else if !items.length && loading}
        {#each Array(6) as _}<div class="skeleton" style="height:76px;border-radius:12px"></div>{/each}
      {:else if !items.length}
        <div class="empty"><div class="big">🔭</div><h3>No {KIND_LABEL[kind]} found for {inst.mc_version}</h3><p class="dim">Try "Show other versions" or another source.</p></div>
      {:else}
        {#each items as it, i (key(it))}
          {@const k = key(it)}
          {@const p = picks[k]}
          {@const has = installedKeys.has(k)}
          <div class="res" class:sel={!!p} in:fly={{ y: 10, duration: 300, delay: (i % 25) * 15 }}>
            <img src={it.icon_url || "/logo.png"} alt="" loading="lazy" />
            <button class="rmeta" onclick={() => openDetails(it)}>
              <div class="row" style="gap:8px"><b class="clamp-1">{it.title}</b><span class="dim small clamp-1">by {it.author ?? "unknown"}</span></div>
              <div class="muted small clamp-1">{it.short_description}</div>
              <div class="dim small row" style="gap:10px"><span class="row" style="gap:4px"><Icon name="download" size={12} />{compact(it.download_count)}</span>{#if it.loaders?.length}<span>{it.loaders.slice(0, 3).map((l) => LOADER_LABEL[l] ?? l).join(" · ")}</span>{/if}</div>
            </button>
            <div class="ract">
              {#if p}
                {#if p.versions === null}
                  <div class="row dim small"><div class="spin" style="width:14px;height:14px"></div> Versions…</div>
                {:else if p.error || !p.versions.length}
                  <span class="chip red" title={p.error}>{p.error ?? "No compatible version"}</span>
                {:else}
                  <select class="input vsel" bind:value={p.chosen} aria-label="Version of {it.title}">
                    {#each p.versions.slice(0, 60) as v}<option value={v.id}>{v.number ?? v.name}{v.type !== "release" ? ` (${v.type})` : ""}</option>{/each}
                  </select>
                {/if}
              {/if}
              {#if has && !p}<span class="chip green">Installed</span>{/if}
              <button class="btn sm" class:primary={!p} class:selected={!!p} onclick={() => toggle(it)}>
                {#if p}<Icon name="check" size={14} /> Selected{:else}{has ? "Reinstall" : "Select"}{/if}
              </button>
            </div>
          </div>
        {/each}
        {#if items.length < total}
          <div style="display:grid;place-items:center;padding:10px"><button class="btn sm" disabled={loading} onclick={() => load(false)}>Load more</button></div>
        {/if}
      {/if}
    </div>

    <footer>
      {#if pickList.length}
        <div class="chips" transition:slide={{ axis: "x", duration: 200 }}>
          {#each pickList.slice(0, 6) as p (key(p.item))}
            <span class="chip accent">{p.item.title}<button class="x" aria-label="Remove {p.item.title}" onclick={() => delete picks[key(p.item)]}><Icon name="x" size={11} /></button></span>
          {/each}
          {#if pickList.length > 6}<span class="chip">+{pickList.length - 6}</span>{/if}
        </div>
      {:else}
        <span class="dim small">Select {KIND_LABEL[kind]} to install. Required libraries are added automatically.</span>
      {/if}
      <span class="spacer"></span>
      <button class="btn ghost" onclick={onclose}>Cancel</button>
      <button class="btn primary" disabled={!readyCount || loadingCount > 0 || planning} onclick={review}>
        {#if planning}<div class="spin"></div>{/if} Review & install ({readyCount})
      </button>
    </footer>
  {:else}
    <div class="results review">
      <p class="muted" style="margin:4px 4px 10px">{step === "review" ? "These will be installed into" : "Installing into"} <b style="color:var(--text)">{inst.name}</b>:</p>
      {#each entries as e (key(e.item))}
        {@const st = progress[key(e.item)]}
        <div class="res" in:fly={{ y: 8, duration: 250 }}>
          <img src={e.item.icon_url || "/logo.png"} alt="" />
          <div class="rmeta static">
            <div class="row" style="gap:8px"><b class="clamp-1">{e.item.title}</b>{#if e.dependency}<span class="chip amber">Required library</span>{/if}{#if e.meta?.replaces}<span class="chip accent">Replaces current</span>{/if}</div>
            {#if e.conflicts?.length}<div class="clash"><Icon name="x" size={12} /> Not compatible with {e.conflicts.join(", ")} — its author says they don't work together.</div>{/if}
            <div class="dim small">{e.version.number ?? e.version.name}{e.version.size ? ` · ${bytes(e.version.size)}` : ""}{e.version.date ? ` · ${ago(e.version.date)}` : ""} · {ALL_TABS.find((t) => t.id === e.item.source)?.label}</div>
          </div>
          <div class="ract">
            {#if st === "busy"}<div class="spin"></div>{:else if st === "done"}<span class="chip green"><Icon name="check" size={12} />Done</span>{:else if st === "error"}<span class="chip red">Failed</span>{:else if step === "review"}<button class="btn ghost sm icon" aria-label="Skip {e.item.title}" onclick={() => (entries = entries.filter((x) => x !== e))}><Icon name="x" size={14} /></button>{/if}
          </div>
        </div>
      {/each}
    </div>
    <footer>
      {#if entries.some((e) => e.conflicts?.length)}
        <span class="clash">{entries.filter((e) => e.conflicts?.length).length} incompatible — remove it with ✕, or install anyway</span>
      {:else}
        <span class="dim small">{entries.filter((e) => e.dependency).length} required {entries.filter((e) => e.dependency).length === 1 ? "library" : "libraries"} added · no known conflicts</span>
      {/if}
      <span class="spacer"></span>
      {#if step === "review"}
        <button class="btn ghost" onclick={() => (step = "browse")}><Icon name="left" size={14} /> Back</button>
        <button class="btn primary" disabled={!entries.length} onclick={install}><Icon name="download" size={15} /> Install {entries.length}</button>
      {:else}
        <div class="row dim small"><div class="spin"></div> Installing…</div>
      {/if}
    </footer>
  {/if}

  {#if focus}
    {@const f = focus}
    <div class="detail" transition:fly={{ x: 40, duration: 260 }}>
      <div class="row">
        <img src={f.icon_url || "/logo.png"} alt="" class="dicon" />
        <div style="flex:1;min-width:0"><h3 class="clamp-1">{f.title}</h3><div class="dim small">by {f.author ?? "unknown"}</div></div>
        <button class="btn ghost sm icon" aria-label="Close details" onclick={() => (focus = null)}><Icon name="x" size={15} /></button>
      </div>
      <div class="row" style="margin:12px 0;gap:8px">
        <button class="btn primary sm" onclick={() => toggle(f)}>{picks[key(f)] ? "Unselect" : "Select"}</button>
        {#if f.page_url}<button class="btn sm" onclick={() => openUrl(f.page_url!)}><Icon name="external" size={13} /> Page</button>{/if}
      </div>
      {#if f.gallery?.length}<img src={f.gallery[0]} alt="" class="dshot" />{/if}
      <div class="prose small">
        {#if f.description_html}{@html sanitize(f.description_html)}{:else if f.description}{@html markdown(f.description)}{:else}<p>{f.short_description}</p>{/if}
      </div>
    </div>
  {/if}
</div>

<style>
  .backdrop { position: fixed; inset: 0; z-index: 90; background: rgba(3, 5, 12, 0.7); backdrop-filter: blur(6px); }
  .shell { position: fixed; z-index: 91; inset: 40px 50px; display: flex; flex-direction: column; overflow: hidden; border-radius: 20px; background: linear-gradient(180deg, rgba(22, 30, 56, 0.98), rgba(12, 17, 33, 0.98)); border: 1px solid var(--border-strong); box-shadow: 0 30px 90px rgba(0, 0, 0, 0.6); }
  header { display: flex; align-items: center; gap: 14px; padding: 16px 16px 12px 22px; border-bottom: 1px solid var(--border); }
  .small { font-size: 12px; }
  .sources { display: inline-flex; padding: 3px; gap: 2px; background: rgba(0, 0, 0, 0.25); border: 1px solid var(--border); border-radius: 11px; }
  .sources button { display: inline-flex; align-items: center; gap: 7px; height: 30px; padding: 0 12px; border: 0; border-radius: 8px; background: transparent; color: var(--text-2); font: 650 12.5px var(--font); cursor: pointer; transition: all 0.2s; }
  .sources button.on { color: white; background: color-mix(in srgb, var(--c) 28%, transparent); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--c) 60%, transparent); }
  .sdot { width: 7px; height: 7px; border-radius: 50%; background: var(--c); }
  .bar { display: flex; align-items: center; gap: 10px; padding: 12px 22px; }
  .search { position: relative; flex: 1; }
  .search :global(svg) { position: absolute; left: 12px; top: 11px; color: var(--text-3); }
  .search input { padding-left: 34px; }
  .check { display: flex; align-items: center; gap: 6px; font-size: 12.5px; color: var(--text-2); cursor: pointer; white-space: nowrap; }
  .check input { accent-color: var(--accent); }
  .results { flex: 1; overflow-y: auto; padding: 4px 22px 14px; display: flex; flex-direction: column; gap: 8px; }
  .res { display: flex; align-items: center; gap: 12px; padding: 10px 12px; border-radius: 12px; border: 1px solid var(--border); background: var(--surface); transition: border-color 0.2s, background 0.2s; }
  .res:hover { border-color: var(--border-strong); }
  .res.sel { border-color: color-mix(in srgb, var(--src) 60%, transparent); background: color-mix(in srgb, var(--src) 8%, transparent); }
  .res > img { width: 48px; height: 48px; border-radius: 10px; object-fit: cover; flex: none; background: rgba(0, 0, 0, 0.3); }
  .rmeta { flex: 1; min-width: 0; display: grid; gap: 3px; border: 0; background: none; color: var(--text); text-align: left; font: inherit; cursor: pointer; padding: 0; }
  .rmeta.static { cursor: default; }
  .ract { display: flex; align-items: center; gap: 8px; flex: none; }
  .vsel { width: 210px; height: 30px; font-size: 12px; }
  .btn.selected { background: color-mix(in srgb, var(--src) 22%, transparent); border-color: color-mix(in srgb, var(--src) 55%, transparent); }
  .clash { display: flex; align-items: center; gap: 6px; margin-top: 3px; font-size: 12px; font-weight: 600; color: #fca5a5; }
  footer { display: flex; align-items: center; gap: 10px; padding: 12px 22px; border-top: 1px solid var(--border); background: rgba(0, 0, 0, 0.2); }
  .chips { display: flex; gap: 6px; flex-wrap: wrap; overflow: hidden; max-height: 54px; }
  .chip .x { border: 0; background: none; color: inherit; cursor: pointer; display: grid; place-items: center; padding: 0 0 0 2px; }
  .empty { text-align: center; padding: 50px 20px; display: grid; justify-items: center; gap: 8px; }
  .empty .big { font-size: 40px; }
  .detail { position: absolute; top: 64px; right: 0; bottom: 0; width: min(420px, 45%); padding: 18px; overflow-y: auto; background: rgba(14, 19, 36, 0.98); border-left: 1px solid var(--border-strong); box-shadow: -20px 0 50px rgba(0, 0, 0, 0.4); }
  .dicon { width: 46px; height: 46px; border-radius: 10px; object-fit: cover; }
  .dshot { width: 100%; border-radius: 10px; margin-bottom: 12px; }
</style>
