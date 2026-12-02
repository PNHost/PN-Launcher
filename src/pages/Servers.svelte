<script lang="ts">
  import { fly, fade } from "svelte/transition";
  import { app } from "../lib/app.svelte";
  import { api, openUrl, type Instance } from "../lib/bridge";
  import { listServers, getServer, listContent, submitServerLink, GAME_MODES, type Server, type ContentItem } from "../lib/pn";
  import { compact, motd, markdown, LOADER_LABEL } from "../lib/format";
  import Icon from "../components/Icon.svelte";
  import Modal from "../components/Modal.svelte";
  import CreateInstance from "../components/CreateInstance.svelte";

  let q = $state("");
  let mode = $state("");
  let version = $state("");
  let edition = $state("java");
  let sort = $state("votes");
  let items = $state<Server[]>([]);
  let total = $state(0);
  let loading = $state(false);
  let failed = $state(false);

  let joining = $state<Server | null>(null);
  let creatingFor = $state<Server | null>(null);
  let packs = $state<ContentItem[] | null>(null);
  let packBusy = $state<string | null>(null);

  app.loadVersions();
  if (!app.instances.length) app.refreshInstances();
  const releases = $derived(app.versions.filter((v) => v.type === "release").slice(0, 60));

  let seq = 0, timer: ReturnType<typeof setTimeout>;
  async function load(reset = true) {
    const my = ++seq;
    loading = true;
    failed = false;
    try {
      const r = await listServers({ q: q || undefined, mode: mode || undefined, version: version || undefined, edition: edition || undefined, sort, limit: 24, offset: reset ? 0 : items.length });
      if (my !== seq) return;
      items = reset ? r.items : [...items, ...r.items];
      total = r.total;
    } catch {
      if (my === seq) { failed = true; if (reset) items = []; }
    } finally {
      if (my === seq) loading = false;
    }
  }
  $effect(() => {
    q; mode; version; edition; sort;
    clearTimeout(timer);
    timer = setTimeout(() => load(true), q ? 300 : 0);
  });

  const joinAddress = (s: Server) => (s.edition === "java" && s.port && s.port !== 25565 ? `${s.ip_address}:${s.port}` : s.ip_address);

  async function openJoin(s: Server) {
    joining = s;
    packs = null;
    try {
      const full = await getServer(s.id);
      if (joining?.id === s.id) joining = { ...s, ...full };
    } catch {}
  }

  const compatible = $derived(
    joining ? app.instances.filter((i) => i.mc_version && (joining!.versions?.length ? joining!.versions.includes(i.mc_version) : true)) : [],
  );

  function play(inst: Instance, s: Server) {
    joining = null;
    app.launch(inst, joinAddress(s));
  }

  async function findPacks(s: Server) {
    packs = null;
    try {
      const byName = await listContent("modpacks", { q: s.name, limit: 6 });
      packs = byName.items.length ? byName.items : (await listContent("modpacks", { version: s.versions?.[0], limit: 6 })).items;
    } catch (e) {
      packs = [];
      app.error(e);
    }
  }

  async function installAndJoin(p: ContentItem, s: Server) {
    if (!p.download_url) return openUrl(p.page_url ?? "");
    packBusy = p.id;
    try {
      const r = await api.installModpack(p.download_url, p.title);
      await app.refreshInstances();
      if (r.instance) play(r.instance, s);
      else app.toast("Prism is importing this modpack. Join from its instance once it's done.", "info");
    } catch (e) {
      app.error(e);
    } finally {
      packBusy = null;
    }
  }

  async function copy(text: string) {
    await navigator.clipboard.writeText(text).catch(() => {});
    app.toast(`Copied ${text}`, "success");
  }
</script>

<div class="page">
  <div class="page-head">
    <div>
      <h1>Server List</h1>
      <p class="muted">Find a server on Planet Nation — the launcher sets up the right version and joins for you.</p>
    </div>
    <span class="spacer"></span>
    <button class="btn" onclick={() => openUrl(submitServerLink({ edition: "java" }))}><Icon name="plus" size={16} /> Add your server</button>
  </div>

  <div class="filters">
    <div class="search">
      <Icon name="search" size={15} />
      <input class="input" placeholder="Search servers, tags, descriptions" bind:value={q} />
    </div>
    <div class="seg">
      <button class:on={edition === "java"} onclick={() => (edition = "java")}>Java</button>
      <button class:on={edition === "bedrock"} onclick={() => (edition = "bedrock")}>Bedrock</button>
      <button class:on={edition === ""} onclick={() => (edition = "")}>All</button>
    </div>
    <select class="input" bind:value={mode} style="width:140px">
      <option value="">All modes</option>
      {#each GAME_MODES as m}<option value={m}>{m}</option>{/each}
    </select>
    <select class="input" bind:value={version} style="width:130px">
      <option value="">Any version</option>
      {#each releases as v}<option value={v.version}>{v.version}</option>{/each}
    </select>
    <select class="input" bind:value={sort} style="width:130px">
      <option value="votes">Most voted</option>
      <option value="players">Most players</option>
      <option value="trending">Trending</option>
      <option value="newest">Newest</option>
    </select>
  </div>

  {#if failed && !items.length}
    <div class="empty"><div class="big">🛰️</div><h2>Couldn't reach Planet Nation</h2><button class="btn" onclick={() => load(true)}><Icon name="refresh" size={15} /> Try again</button></div>
  {:else if !items.length && loading}
    <div class="slist">{#each Array(6) as _}<div class="skeleton" style="height:118px"></div>{/each}</div>
  {:else if !items.length}
    <div class="empty" in:fade><div class="big">🌌</div><h2>No servers found</h2><p>Try another search, or list your own server.</p></div>
  {:else}
    <div class="slist">
      {#each items as s, i (s.id)}
        <div class="srv card hover" in:fly={{ y: 16, duration: 420, delay: (i % 24) * 30 }}>
          {#if s.banner_url}<div class="banner" style="background-image:url('{s.banner_url}')"></div>{/if}
          <div class="rank">#{i + 1}</div>
          <img class="icon pixel" src={s.live_favicon || s.icon_url || "/logo.png"} alt="" loading="lazy" />
          <div class="mid">
            <div class="row" style="gap:8px">
              <h3 class="clamp-1">{s.name}</h3>
              {#if s.rating}<span class="chip amber"><Icon name="star" size={11} fill />{s.rating}</span>{/if}
            </div>
            <div class="motd clamp-2">{@html motd(s.motd || s.short_description || "")}</div>
            <div class="tags">
              {#each (s.game_modes ?? []).slice(0, 3) as g}<span class="chip accent">{g}</span>{/each}
              {#if s.versions?.length}<span class="chip">{s.versions[0]}{s.versions.length > 1 ? ` – ${s.versions[s.versions.length - 1]}` : ""}</span>{/if}
              {#if s.software}<span class="chip">{s.software}</span>{/if}
              <span class="chip"><Icon name="heart" size={11} /> {compact(s.vote_count)}</span>
            </div>
          </div>
          <div class="right">
            <div class="chip" class:green={s.is_online} class:red={!s.is_online}>
              <span class="dot" class:on={s.is_online} class:off={!s.is_online}></span>
              {s.is_online ? `${compact(s.player_count)} / ${compact(s.max_players)}` : "Offline"}
            </div>
            <button class="addr mono" onclick={() => copy(s.address)} title="Copy address">{s.address} <Icon name="copy" size={12} /></button>
            {#if s.edition === "java"}
              <button class="btn play" onclick={() => openJoin(s)}><Icon name="play" size={15} fill /> Join</button>
            {:else}
              <span class="chip">Bedrock Edition</span>
            {/if}
          </div>
        </div>
      {/each}
    </div>
    {#if items.length < total}
      <div style="display:grid;place-items:center;margin-top:20px">
        <button class="btn" disabled={loading} onclick={() => load(false)}>{#if loading}<div class="spin"></div>{/if} Load more</button>
      </div>
    {/if}
  {/if}
</div>

{#if joining}
  {@const s = joining}
  <Modal title="Join {s.name}" width={680} onclose={() => (joining = null)}>
    <div class="jhead">
      <img class="pixel" src={s.live_favicon || s.icon_url || "/logo.png"} alt="" />
      <div style="flex:1;min-width:0">
        <div class="motd">{@html motd(s.motd || "")}</div>
        <div class="tags" style="margin-top:8px">
          <span class="chip mono">{joinAddress(s)}</span>
          {#each s.versions ?? [] as v}<span class="chip">{v}</span>{/each}
        </div>
      </div>
      <div class="col" style="gap:6px">
        {#if s.discord_url}<button class="btn sm" onclick={() => openUrl(s.discord_url!)}><Icon name="discord" size={14} /> Discord</button>{/if}
        <button class="btn sm" onclick={() => openUrl(s.page_url)}><Icon name="external" size={14} /> Page</button>
      </div>
    </div>

    <h3 style="margin:20px 0 10px">Play with one of your instances</h3>
    <div class="col" style="gap:8px">
      {#each compatible as inst (inst.id)}
        <button class="opt" onclick={() => play(inst, s)}>
          <div class="ib">{inst.name[0]?.toUpperCase()}</div>
          <div style="flex:1;min-width:0">
            <div class="clamp-1" style="font-weight:650">{inst.name}</div>
            <div class="dim" style="font-size:12px">{inst.mc_version} · {inst.loader ? LOADER_LABEL[inst.loader] : "Vanilla"}</div>
          </div>
          <span class="btn play sm"><Icon name="play" size={13} fill /> Join</span>
        </button>
      {:else}
        <p class="dim">None of your instances match {s.versions?.join(", ") || "this server"} yet.</p>
      {/each}
      <button class="btn primary" onclick={() => { creatingFor = s; }}>
        <Icon name="plus" size={16} /> Set up Minecraft {s.versions?.[0] ?? ""} and join
      </button>
    </div>

    <h3 style="margin:22px 0 6px">Modded server?</h3>
    <p class="dim" style="margin-bottom:10px">Install a modpack from Planet Nation and join with it.</p>
    {#if packs === null}
      <button class="btn" onclick={() => findPacks(s)}><Icon name="search" size={15} /> Find modpacks for this server</button>
    {:else}
      <div class="col" style="gap:8px">
        {#each packs as p (p.id)}
          <div class="opt static">
            <img src={p.icon_url || "/logo.png"} alt="" class="pimg" />
            <div style="flex:1;min-width:0">
              <div class="clamp-1" style="font-weight:650">{p.title}</div>
              <div class="dim clamp-1" style="font-size:12px">{(p.loaders ?? []).map((l) => LOADER_LABEL[l] ?? l).join(", ")} · {(p.game_versions ?? []).slice(0, 3).join(", ")}</div>
            </div>
            <button class="btn primary sm" disabled={packBusy === p.id} onclick={() => installAndJoin(p, s)}>
              {#if packBusy === p.id}<div class="spin" style="width:14px;height:14px"></div>{/if} Install & join
            </button>
          </div>
        {:else}
          <p class="dim">No matching modpacks found.</p>
        {/each}
      </div>
    {/if}

    {#if s.description}
      <h3 style="margin:22px 0 8px">About</h3>
      <div class="prose">{@html markdown(s.description)}</div>
    {/if}
  </Modal>
{/if}

{#if creatingFor}
  {@const s = creatingFor}
  <CreateInstance
    preset={{ name: s.name, version: s.versions?.[0] }}
    onclose={() => (creatingFor = null)}
    oncreated={(inst) => { creatingFor = null; play(inst, s); }}
  />
{/if}

<style>
  .filters { display: flex; gap: 10px; align-items: center; margin-bottom: 18px; flex-wrap: wrap; }
  .search { position: relative; flex: 1; min-width: 240px; }
  .search :global(svg) { position: absolute; left: 12px; top: 11px; color: var(--text-3); }
  .search input { padding-left: 34px; }
  .slist { display: grid; gap: 12px; }
  .srv { position: relative; display: flex; align-items: center; gap: 16px; padding: 16px 18px 16px 16px; overflow: hidden; }
  .banner { position: absolute; inset: 0; background-size: cover; background-position: center; opacity: 0.12; mask-image: linear-gradient(90deg, transparent 20%, black); transition: opacity 0.4s; pointer-events: none; }
  .srv:hover .banner { opacity: 0.22; }
  .rank { position: relative; width: 30px; text-align: center; font-weight: 800; color: var(--text-3); font-size: 13px; }
  .icon { position: relative; width: 64px; height: 64px; border-radius: 12px; flex: none; background: rgba(0, 0, 0, 0.35); box-shadow: 0 6px 20px rgba(0, 0, 0, 0.35); }
  .mid { position: relative; flex: 1; min-width: 0; display: grid; gap: 6px; }
  .motd { font-family: var(--mono); font-size: 12.5px; color: var(--text-2); line-height: 1.45; }
  .tags { display: flex; flex-wrap: wrap; gap: 6px; }
  .right { position: relative; display: grid; justify-items: end; gap: 8px; flex: none; }
  .addr { border: 0; background: none; color: var(--text-3); font-size: 12px; cursor: pointer; display: inline-flex; align-items: center; gap: 6px; padding: 0; }
  .addr:hover { color: var(--text); }
  .jhead { display: flex; gap: 14px; align-items: flex-start; }
  .jhead > img { width: 72px; height: 72px; border-radius: 14px; flex: none; background: rgba(0, 0, 0, 0.35); }
  .opt { display: flex; align-items: center; gap: 12px; padding: 10px 12px; border-radius: 12px; border: 1px solid var(--border); background: var(--surface); color: var(--text); text-align: left; cursor: pointer; font: inherit; transition: all 0.2s var(--ease); }
  .opt:not(.static):hover { border-color: rgba(61, 220, 151, 0.5); background: rgba(61, 220, 151, 0.06); transform: translateX(3px); }
  .opt.static { cursor: default; }
  .ib { width: 38px; height: 38px; border-radius: 10px; display: grid; place-items: center; font-weight: 800; background: linear-gradient(135deg, #2a3a6e, #3b2a6e); flex: none; }
  .pimg { width: 38px; height: 38px; border-radius: 10px; object-fit: cover; flex: none; }
</style>
