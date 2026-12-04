<script lang="ts">
  // Create a server that runs on this computer. Server software comes from the official sources.
  import { untrack } from "svelte";
  import { api, openUrl, type LoaderVersion, type LocalServer, type ServerKind } from "../lib/bridge";
  import { app } from "../lib/app.svelte";
  import Modal from "./Modal.svelte";
  import Icon from "./Icon.svelte";

  let { onclose, oncreated, usedPorts = [] }: { onclose: () => void; oncreated: (s: LocalServer) => void; usedPorts?: number[] } = $props();

  const KINDS: { id: ServerKind; label: string; sub: string; source: string; modded?: boolean; pn?: boolean; proxy?: boolean }[] = [
    { id: "vanilla", label: "Vanilla", sub: "The plain Minecraft server", source: "Mojang", pn: true },
    { id: "paper", label: "Paper", sub: "Faster, runs plugins", source: "PaperMC", pn: true },
    { id: "purpur", label: "Purpur", sub: "Paper with more options", source: "PurpurMC", pn: true },
    { id: "folia", label: "Folia", sub: "Multithreaded Paper for big servers", source: "PaperMC", pn: true },
    { id: "fabric", label: "Fabric", sub: "Lightweight mods", source: "FabricMC", modded: true },
    { id: "quilt", label: "Quilt", sub: "Fabric-compatible mods", source: "QuiltMC", modded: true },
    { id: "forge", label: "Forge", sub: "Classic big modpacks", source: "MinecraftForge", modded: true },
    { id: "neoforge", label: "NeoForge", sub: "Modern Forge mods", source: "NeoForged", modded: true },
    { id: "velocity", label: "Velocity", sub: "Proxy linking several servers", source: "PaperMC", pn: true, proxy: true },
    { id: "bungeecord", label: "BungeeCord", sub: "Classic server proxy", source: "SpigotMC", pn: true, proxy: true },
  ];

  let kind = $state<ServerKind>("paper");
  let name = $state("My server");
  let mc = $state("");
  let kindVersions = $state<string[] | null>(null);
  let loaderVersions = $state<LoaderVersion[]>([]);
  let loaderVersion = $state("");
  let lvLoading = $state(false);
  let memory = $state(4096);
  let port = $state(untrack(() => { let p = 25565; while (usedPorts.includes(p)) p++; return p; }));
  let motd = $state("A Minecraft server");
  let gamemode = $state("survival");
  let difficulty = $state("easy");
  let maxPlayers = $state(10);
  let onlineMode = $state(true);
  let eula = $state(false);
  let creating = $state(false);
  let systemMem = $state(16384);

  const info = $derived(KINDS.find((k) => k.id === kind)!);

  $effect(() => {
    app.loadVersions();
    api.globalSettings().then((g) => (systemMem = g.system_mem || 16384)).catch(() => {});
  });

  // Minecraft versions: Paper and Purpur publish their own lists; the rest use Mojang's releases.
  $effect(() => {
    const k = kind;
    kindVersions = null;
    if (k === "paper" || k === "purpur" || k === "folia" || k === "velocity" || k === "bungeecord") {
      api.serverVersions(k).then((v) => { if (k === kind) kindVersions = v; }).catch((e) => { app.error(e); kindVersions = []; });
    } else {
      kindVersions = app.versions.filter((v) => v.type === "release").map((v) => v.version);
    }
  });
  $effect(() => {
    // Default to the newest stable build (skip Velocity -SNAPSHOT builds).
    if (kindVersions && !kindVersions.includes(mc)) mc = kindVersions.find((v) => !/snapshot/i.test(v)) ?? kindVersions[0] ?? "";
  });
  $effect(() => {
    memory = info.proxy ? 1024 : info.modded ? 6144 : 4096;
  });

  $effect(() => {
    const k = kind, v = mc;
    loaderVersions = [];
    loaderVersion = "";
    if (!info.modded || !v) return;
    lvLoading = true;
    api.loaderVersions(k, v)
      .then((lv) => {
        if (k !== kind || v !== mc) return;
        loaderVersions = lv;
        loaderVersion = (lv.find((x) => x.recommended) ?? lv[0])?.version ?? "";
      })
      .catch(() => (loaderVersions = []))
      .finally(() => (lvLoading = false));
  });

  async function create() {
    creating = true;
    try {
      const s = await api.createLocalServer({
        name, kind, mc_version: mc, loader_version: info.modded ? loaderVersion : null,
        memory_mb: memory, port, eula, ...(info.proxy ? {} : { motd, gamemode, difficulty, max_players: maxPlayers, online_mode: onlineMode }),
      });
      app.toast(`Setting up ${s.name} — downloading ${info.label} from ${info.pn ? "Planet Nation" : info.source}`, "success");
      oncreated(s);
      onclose();
    } catch (e) {
      app.error(e);
    } finally {
      creating = false;
    }
  }

  const gb = (mb: number) => (mb / 1024).toFixed(mb % 1024 ? 1 : 0);
  const maxMem = $derived(Math.max(2048, Math.min(systemMem - 2048, 32768)));
  const canCreate = $derived(!!name.trim() && !!mc && (!info.modded || !!loaderVersion) && eula && port > 0 && port < 65536 && !creating);
</script>

<Modal title="New server on this PC" {onclose} width={680}>
  <div class="col" style="gap:16px">
    <div class="kinds">
      {#each KINDS as k}
        <button class="kind" class:on={kind === k.id} onclick={() => (kind = k.id)}>
          <b>{k.label}</b><span>{k.sub}</span>
        </button>
      {/each}
    </div>
    <div class="dim small src"><Icon name="shield" size={13} /> {#if info.pn}{info.label} comes from Planet Nation's server jar mirror (hash-checked), or straight from {info.source} if Planet Nation doesn't have that version.{:else}{info.label} is downloaded from {info.source}'s official servers.{/if}</div>

    <div class="row" style="gap:10px;flex-wrap:wrap">
      <label class="field" style="flex:1;min-width:200px">Name<input class="input" bind:value={name} maxlength="100" /></label>
      <label class="field" style="width:170px">{info.proxy ? `${info.label} version` : "Minecraft"}
        {#if kindVersions === null}<div class="row dim small" style="height:38px"><div class="spin"></div></div>
        {:else}
          <select class="input" bind:value={mc}>{#each kindVersions as v}<option value={v}>{v}</option>{/each}</select>
        {/if}
      </label>
      {#if info.modded}
        <label class="field" style="width:190px">{info.label} version
          {#if lvLoading}<div class="row dim small" style="height:38px"><div class="spin"></div></div>
          {:else if loaderVersions.length}
            <select class="input" bind:value={loaderVersion}>{#each loaderVersions as lv}<option value={lv.version}>{lv.version}{lv.recommended ? " ★" : ""}</option>{/each}</select>
          {:else}<span class="chip red" style="height:38px">Not for {mc}</span>{/if}
        </label>
      {/if}
    </div>

    <div class="row" style="gap:16px;flex-wrap:wrap;align-items:flex-end">
      <label class="field" style="flex:1;min-width:220px">Memory: <b>{gb(memory)} GB</b>
        <input type="range" min="1024" max={maxMem} step="256" bind:value={memory} />
      </label>
      <label class="field" style="width:110px">Port<input class="input" type="number" min="1" max="65535" bind:value={port} /></label>
      {#if !info.proxy}<label class="field" style="width:110px">Max players<input class="input" type="number" min="1" max="1000" bind:value={maxPlayers} /></label>{/if}
    </div>

    {#if info.proxy}
      <div class="note"><Icon name="servers" size={15} /><div>A proxy lets players move between your servers. After it's created, add your servers to <span class="mono">{kind === "velocity" ? "velocity.toml" : "config.yml"}</span> (Properties tab), and give those servers other ports than the proxy.</div></div>
    {:else}

    <div class="row" style="gap:10px;flex-wrap:wrap">
      <label class="field" style="flex:1;min-width:200px">Message of the day<input class="input" bind:value={motd} maxlength="120" /></label>
      <label class="field" style="width:130px">Game mode
        <select class="input" bind:value={gamemode}>{#each ["survival", "creative", "adventure", "spectator"] as g}<option value={g}>{g[0].toUpperCase() + g.slice(1)}</option>{/each}</select>
      </label>
      <label class="field" style="width:120px">Difficulty
        <select class="input" bind:value={difficulty}>{#each ["peaceful", "easy", "normal", "hard"] as d}<option value={d}>{d[0].toUpperCase() + d.slice(1)}</option>{/each}</select>
      </label>
    </div>
    <label class="tog"><input type="checkbox" bind:checked={onlineMode} /> Only allow players with a real Minecraft account (online mode)</label>
    {/if}
  </div>

  {#snippet footer()}
    <label class="tog eula"><input type="checkbox" bind:checked={eula} /> I accept the <button class="link" onclick={() => openUrl("https://aka.ms/MinecraftEULA")}>Minecraft EULA</button></label>
    <span class="spacer"></span>
    <button class="btn ghost" onclick={onclose}>Cancel</button>
    <button class="btn primary" disabled={!canCreate} onclick={create}>
      {#if creating}<div class="spin"></div>{:else}<Icon name="plus" size={16} />{/if} Create server
    </button>
  {/snippet}
</Modal>

<style>
  .kinds { display: grid; grid-template-columns: repeat(auto-fill, minmax(140px, 1fr)); gap: 8px; }
  .kind { display: grid; gap: 3px; padding: 11px 12px; border-radius: 12px; border: 1px solid var(--border); background: var(--surface); color: var(--text-2); font: inherit; text-align: left; cursor: pointer; transition: all 0.18s var(--ease); }
  .kind b { color: var(--text); font-size: 13.5px; }
  .kind span { font-size: 11.5px; }
  .kind:hover { border-color: var(--border-strong); transform: translateY(-1px); }
  .kind.on { background: rgba(91, 140, 255, 0.14); border-color: rgba(91, 140, 255, 0.6); box-shadow: 0 4px 16px rgba(91, 140, 255, 0.2); }
  .src { display: flex; align-items: center; gap: 6px; margin-top: -6px; }
  .small { font-size: 12px; }
  .tog { display: inline-flex; align-items: center; gap: 7px; font-size: 12.5px; color: var(--text-2); cursor: pointer; }
  .tog input, input[type="range"] { accent-color: var(--accent); }
  input[type="range"] { width: 100%; margin-top: 10px; }
  .link { border: 0; background: none; padding: 0; color: var(--accent); font: inherit; cursor: pointer; text-decoration: underline; }
  .eula { margin-right: auto; }
  .note { display: flex; align-items: flex-start; gap: 8px; padding: 10px 12px; border-radius: 10px; font-size: 12.5px; line-height: 1.5; background: rgba(91, 140, 255, 0.1); border: 1px solid rgba(91, 140, 255, 0.3); color: var(--text-2); }
</style>
