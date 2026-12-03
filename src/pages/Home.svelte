<script lang="ts">
  import { onMount } from "svelte";
  import { fly } from "svelte/transition";
  import { app } from "../lib/app.svelte";
  import { api } from "../lib/bridge";
  import { latestRelease, listServers, listContent, avatar, type Server, type ContentItem } from "../lib/pn";
  import { duration, ago, motd, compact, sanitize, LOADER_LABEL } from "../lib/format";
  import InstanceIcon from "../components/InstanceIcon.svelte";
  import Icon from "../components/Icon.svelte";
  import Modal from "../components/Modal.svelte";
  import PlayButton from "../components/PlayButton.svelte";

  const account = $derived(app.account);
  let news = $state<Awaited<ReturnType<typeof latestRelease>>>(null);
  let servers = $state<Server[] | null>(null);
  let packs = $state<ContentItem[] | null>(null);
  let showNotes = $state(false);

  const last = $derived(app.instances[0]);
  const recent = $derived(app.instances.slice(0, 6));
  const hour = new Date().getHours();
  const greet = hour < 5 ? "Good night" : hour < 12 ? "Good morning" : hour < 18 ? "Good afternoon" : "Good evening";

  onMount(() => {
    latestRelease().then((n) => (news = n)).catch(() => {});
    listServers({ sort: "players", limit: 6, edition: "java" }).then((r) => (servers = r.items)).catch(() => (servers = []));
    listContent("modpacks", { limit: 6 }).then((r) => (packs = r.items)).catch(() => (packs = []));
  });
</script>

<div class="page">
  <section class="hero" in:fly={{ y: 20, duration: 600 }}>
    <div class="hero-text">
      <div class="eyebrow">{greet}</div>
      <h1>{app.user?.preferred_username ?? "Explorer"}, ready to <span class="grad-text">play?</span></h1>
      {#if last}
        <p class="muted">Jump back into <b style="color:var(--text)">{last.name}</b> · {last.mc_version}{last.loader ? ` · ${LOADER_LABEL[last.loader]}` : ""} · {duration(last.total_played)}</p>
        <div class="row" style="margin-top:20px">
          <PlayButton inst={last} size="lg" />
          <button class="btn lg" onclick={() => app.go("instances")}><Icon name="instances" /> All instances</button>
        </div>
      {:else}
        <p class="muted">Create your first instance — any Minecraft Java version, vanilla or modded.</p>
        <div class="row" style="margin-top:20px">
          <button class="btn primary lg" onclick={() => app.go("instances")}><Icon name="plus" /> Create an instance</button>
          <button class="btn lg" onclick={() => { app.browseKind = "modpacks"; app.go("browse"); }}><Icon name="browse" /> Browse modpacks</button>
        </div>
      {/if}
    </div>
    <div class="skin">
      {#if account}
        <img src={avatar(account.name, "full", 400)} alt={account.name} />
        <div class="skin-name chip"><span class="dot on"></span>{account.name}</div>
      {:else}
        <div class="no-acc glass">
          <Icon name="user" size={28} />
          <p class="muted">No Minecraft account yet</p>
          <button class="btn sm" onclick={() => app.addAccount()}>Add Microsoft account</button>
        </div>
      {/if}
    </div>
  </section>

  {#if recent.length > 1}
    <div class="section-title"><h2>Recent</h2><span class="spacer"></span><button class="btn ghost sm" onclick={() => app.go("instances")}>See all <Icon name="right" size={14} /></button></div>
    <div class="recent">
      {#each recent as inst, i (inst.id)}
        <button class="rcard card hover" in:fly={{ y: 16, duration: 450, delay: 60 * i }} onclick={() => app.launch(inst)}>
          <div class="rcover" style="--h:{(inst.name.charCodeAt(0) * 37) % 360}">
            <InstanceIcon {inst} cover />
            {#if app.games[inst.id] === "running"}<span class="chip green rlive"><span class="dot on"></span>Running</span>{:else}<div class="rplay"><Icon name="play" size={20} fill /></div>{/if}
          </div>
          <div class="rmeta">
            <div class="clamp-1" style="font-weight:650">{inst.name}</div>
            <div class="dim">{inst.mc_version} · {inst.loader ? LOADER_LABEL[inst.loader] : "Vanilla"}</div>
          </div>
        </button>
      {/each}
    </div>
  {/if}

  <div class="two">
    <div>
      <div class="section-title"><h2>Popular servers</h2><span class="spacer"></span><button class="btn ghost sm" onclick={() => app.go("servers")}>Server list <Icon name="right" size={14} /></button></div>
      <div class="col" style="gap:8px">
        {#if servers === null}
          {#each Array(4) as _}<div class="skeleton" style="height:62px"></div>{/each}
        {:else}
          {#each servers as s, i (s.id)}
            <button class="srow card hover" in:fly={{ x: -14, duration: 400, delay: 50 * i }} onclick={() => app.go("servers")}>
              <img class="sicon pixel" src={s.live_favicon || s.icon_url || "/logo.png"} alt="" />
              <div style="flex:1;min-width:0">
                <div class="clamp-1" style="font-weight:650">{s.name}</div>
                <div class="clamp-1 motd">{@html motd(s.motd?.split("\n")[0] ?? s.short_description ?? "")}</div>
              </div>
              <div class="chip" class:green={s.is_online}><span class="dot" class:on={s.is_online}></span>{s.is_online ? `${compact(s.player_count)} online` : "Offline"}</div>
            </button>
          {:else}
            <div class="dim">Couldn't load the server list.</div>
          {/each}
        {/if}
      </div>
    </div>

    <div>
      <div class="section-title"><h2>What's new</h2></div>
      {#if news?.found}
        <button class="news card hover" onclick={() => (showNotes = true)}>
          {#if news.image}<img src={news.image} alt="" />{/if}
          <div class="news-body">
            <span class="chip accent">Minecraft {news.version}</span>
            <h3>{news.title}</h3>
            <p class="dim">{news.date ? ago(news.date) : ""} · Read the patch notes</p>
          </div>
        </button>
      {:else}
        <div class="skeleton" style="height:220px"></div>
      {/if}
    </div>
  </div>

  <div class="section-title"><h2>New modpacks on Planet Nation</h2><span class="spacer"></span><button class="btn ghost sm" onclick={() => { app.browseKind = "modpacks"; app.go("browse"); }}>Browse <Icon name="right" size={14} /></button></div>
  <div class="grid">
    {#if packs === null}
      {#each Array(3) as _}<div class="skeleton" style="height:96px"></div>{/each}
    {:else}
      {#each packs.slice(0, 6) as p, i (p.id)}
        <button class="pack card hover" in:fly={{ y: 14, duration: 400, delay: 50 * i }} onclick={() => { app.browseKind = "modpacks"; app.go("browse"); }}>
          <img src={p.icon_url || "/logo.png"} alt="" />
          <div style="min-width:0">
            <div class="clamp-1" style="font-weight:650">{p.title}</div>
            <div class="dim clamp-2" style="font-size:12px;margin-top:3px">{p.short_description}</div>
          </div>
        </button>
      {/each}
    {/if}
  </div>
</div>

{#if showNotes && news?.found}
  <Modal title={news.title} width={760} onclose={() => (showNotes = false)}>
    {#if news.image}<img src={news.image} alt="" style="width:100%;border-radius:14px;margin-bottom:14px" />{/if}
    <div class="prose">{@html sanitize(news.body ?? "")}</div>
    <p class="dim" style="margin-top:12px;font-size:12px">Patch notes by Mojang Studios.</p>
  </Modal>
{/if}

<style>
  .hero { position: relative; display: flex; align-items: center; gap: 30px; min-height: 280px; padding: 34px 38px; border-radius: 24px; overflow: hidden; background: radial-gradient(600px 300px at 85% 30%, rgba(138, 91, 255, 0.35), transparent 70%), radial-gradient(500px 280px at 10% 110%, rgba(61, 220, 151, 0.18), transparent 70%), linear-gradient(135deg, rgba(91, 140, 255, 0.18), rgba(20, 26, 50, 0.4)); border: 1px solid var(--border-strong); }
  .hero::before { content: ""; position: absolute; inset: 0; background-image: linear-gradient(rgba(255,255,255,0.035) 1px, transparent 1px), linear-gradient(90deg, rgba(255,255,255,0.035) 1px, transparent 1px); background-size: 32px 32px; mask-image: linear-gradient(90deg, transparent, black 60%); pointer-events: none; }
  .hero-text { flex: 1; position: relative; }
  .hero h1 { font-size: 36px; line-height: 1.1; margin: 6px 0 10px; }
  .eyebrow { font-size: 12px; font-weight: 700; text-transform: uppercase; letter-spacing: 0.14em; color: #b9cbff; }
  .skin { position: relative; width: 210px; height: 230px; display: grid; place-items: center; flex: none; }
  .skin img { height: 240px; filter: drop-shadow(0 20px 30px rgba(0, 0, 0, 0.5)); animation: idle 4s ease-in-out infinite; }
  @keyframes idle { 50% { transform: translateY(-6px); } }
  .skin-name { position: absolute; bottom: -6px; }
  .no-acc { padding: 22px; display: grid; justify-items: center; gap: 10px; text-align: center; }
  .recent { display: grid; grid-template-columns: repeat(auto-fill, minmax(160px, 1fr)); gap: 14px; }
  .rcard { padding: 0; overflow: hidden; cursor: pointer; color: var(--text); text-align: left; font: inherit; }
  .rcover { position: relative; height: 96px; display: grid; place-items: center; background: linear-gradient(135deg, hsl(var(--h) 60% 35%), hsl(calc(var(--h) + 50) 60% 22%)); font-size: 34px; font-weight: 900; color: rgba(255, 255, 255, 0.85); }
  .rplay { position: absolute; inset: 0; display: grid; place-items: center; background: rgba(0, 0, 0, 0.45); opacity: 0; transition: opacity 0.25s; color: var(--green); }
  .rcard:hover .rplay { opacity: 1; }
  .rlive { position: absolute; top: 8px; left: 8px; font-size: 11px; }
  .rmeta { padding: 10px 12px 12px; }
  .rmeta .dim { font-size: 12px; margin-top: 2px; }
  .two { display: grid; grid-template-columns: 1.2fr 1fr; gap: 24px; }
  .srow { display: flex; align-items: center; gap: 12px; padding: 10px 12px; cursor: pointer; color: var(--text); text-align: left; font: inherit; }
  .sicon { width: 40px; height: 40px; border-radius: 9px; flex: none; background: rgba(0, 0, 0, 0.3); }
  .motd { font-size: 12px; color: var(--text-3); margin-top: 2px; }
  .news { padding: 0; overflow: hidden; width: 100%; text-align: left; cursor: pointer; color: var(--text); font: inherit; }
  .news img { width: 100%; height: 170px; object-fit: cover; display: block; transition: transform 0.6s var(--ease); }
  .news:hover img { transform: scale(1.04); }
  .news-body { padding: 14px 16px 16px; display: grid; gap: 6px; justify-items: start; }
  .pack { display: flex; gap: 12px; padding: 12px; align-items: center; text-align: left; cursor: pointer; color: var(--text); font: inherit; }
  .pack img { width: 54px; height: 54px; border-radius: 12px; object-fit: cover; flex: none; background: rgba(0, 0, 0, 0.3); }
  @media (max-width: 1150px) { .two { grid-template-columns: 1fr; } }
</style>
