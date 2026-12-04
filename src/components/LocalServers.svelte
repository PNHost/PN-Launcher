<script lang="ts">
  // Servers running on this computer — like the panel view, but the launcher runs Java itself.
  import { onMount, onDestroy, tick } from "svelte";
  import { fly, fade } from "svelte/transition";
  import { app } from "../lib/app.svelte";
  import { api, on, openUrl, type LocalServer, type LocalServerStats } from "../lib/bridge";
  import { bytes, uptime, ansi, LOADER_LABEL } from "../lib/format";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";
  import InstancePicker from "./InstancePicker.svelte";
  import NewLocalServer from "./NewLocalServer.svelte";
  import ServerPlugins from "./ServerPlugins.svelte";
  import type { Platform } from "../lib/plugins";

  const KIND_LABEL: Record<string, string> = { vanilla: "Vanilla", paper: "Paper", purpur: "Purpur", folia: "Folia", velocity: "Velocity", bungeecord: "BungeeCord", ...LOADER_LABEL };
  const MODDED = ["fabric", "quilt", "forge", "neoforge"];
  const PROXY = ["velocity", "bungeecord"];
  const PLUGINS = ["paper", "purpur", "folia", "velocity", "bungeecord"];

  let servers = $state<LocalServer[] | null>(null);
  let stats = $state<Record<string, LocalServerStats>>({});
  let selId = $state<string | null>(null);
  let tab = $state<"console" | "properties" | "content" | "settings">("console");
  let lines = $state<string[]>([]);
  let cmd = $state("");
  let consoleEl = $state<HTMLDivElement>();
  let history: string[] = [];
  let hIdx = -1;
  let lan = $state<string | null>(null);
  let creating = $state(false);
  let joinFor = $state<LocalServer | null>(null);
  let copyFor = $state<LocalServer | null>(null);
  let confirmDelete = $state<LocalServer | null>(null);
  let props = $state<[string, string][] | null>(null);
  let propFilter = $state("");
  let savingProps = $state(false);
  let editName = $state("");
  let editMem = $state(4096);
  let editPort = $state(25565);
  let cfgText = $state<string | null | undefined>(undefined);
  let savingCfg = $state(false);
  let poll: ReturnType<typeof setInterval>;
  const unlisten: (() => void)[] = [];

  const sel = $derived(servers?.find((s) => s.id === selId) ?? null);
  const live = (s?: string) => s === "starting" || s === "running" || s === "stopping";
  const addr = (s: LocalServer, host = "localhost") => (s.port === 25565 ? host : `${host}:${s.port}`);

  async function load() {
    try {
      servers = await api.localServers();
      if ((!selId || !servers.find((s) => s.id === selId)) && servers.length) select(servers[0].id);
    } catch (e) {
      app.error(e);
      servers = [];
    }
  }

  async function select(id: string) {
    selId = id;
    props = null;
    const s = servers?.find((x) => x.id === id);
    if (s) { editName = s.name; editMem = s.memory_mb; editPort = s.port; }
    cfgText = undefined;
    lines = await api.localServerLog(id).catch(() => []);
    await tick();
    if (consoleEl) consoleEl.scrollTop = consoleEl.scrollHeight;
    if (tab === "properties") loadProps();
  }

  async function act(fn: () => Promise<unknown>) {
    try {
      await fn();
    } catch (e) {
      app.error(e);
    }
  }

  async function send() {
    const c = cmd.trim();
    if (!c || !selId) return;
    history = [c, ...history.slice(0, 50)];
    hIdx = -1;
    cmd = "";
    act(() => api.localServerCommand(selId!, c));
  }
  function histKey(e: KeyboardEvent) {
    if (e.key === "Enter") return send();
    if (e.key === "ArrowUp" && history.length) { hIdx = Math.min(hIdx + 1, history.length - 1); cmd = history[hIdx]; e.preventDefault(); }
    if (e.key === "ArrowDown") { hIdx = Math.max(hIdx - 1, -1); cmd = hIdx < 0 ? "" : history[hIdx]; e.preventDefault(); }
  }

  async function loadCfg() {
    if (!selId) return;
    cfgText = await api.proxyConfig(selId).catch((e) => { app.error(e); return null; });
  }
  async function saveCfg() {
    if (!sel || cfgText == null) return;
    savingCfg = true;
    try {
      await api.saveProxyConfig(sel.id, cfgText);
      app.toast(live(sel.state) ? "Saved — restart the proxy to apply" : "Config saved", "success");
    } catch (e) {
      app.error(e);
    } finally {
      savingCfg = false;
    }
  }

  async function loadProps() {
    if (!selId) return;
    props = await api.serverProperties(selId).catch((e) => { app.error(e); return []; });
  }
  async function saveProps() {
    if (!sel || !props) return;
    savingProps = true;
    try {
      await api.saveServerProperties(sel.id, Object.fromEntries(props));
      app.toast(live(sel.state) ? "Saved — restart the server to apply" : "Properties saved", "success");
      await load();
    } catch (e) {
      app.error(e);
    } finally {
      savingProps = false;
    }
  }

  async function saveSettings() {
    if (!sel) return;
    await act(async () => {
      await api.updateLocalServer(sel.id, editName, editMem, editPort !== sel.port ? editPort : null);
      app.toast("Server settings saved", "success");
      await load();
    });
  }

  async function del(s: LocalServer) {
    confirmDelete = null;
    await act(async () => {
      await api.deleteLocalServer(s.id);
      app.toast(`Deleted ${s.name}`, "success");
      selId = null;
      await load();
    });
  }

  async function copyMods(s: LocalServer, instance: string) {
    copyFor = null;
    await act(async () => {
      const r = await api.copyModsToServer(s.id, instance);
      app.toast(`Copied ${r.copied.length} mod${r.copied.length === 1 ? "" : "s"}${r.skipped.length ? ` — left out ${r.skipped.length} client-only (${r.skipped.slice(0, 3).join(", ")}${r.skipped.length > 3 ? "…" : ""})` : ""}`, "success");
    });
  }

  $effect(() => {
    if (tab === "properties" && selId && sel) {
      if (PROXY.includes(sel.kind)) { if (cfgText === undefined) loadCfg(); }
      else if (props === null) loadProps();
    }
  });

  onMount(async () => {
    load();
    api.lanAddress().then((a) => (lan = a)).catch(() => {});
    unlisten.push(await on<{ id: string; line: string }>("local-server", async (m) => {
      if (m.id !== selId) return;
      const stick = !consoleEl || consoleEl.scrollHeight - consoleEl.scrollTop - consoleEl.clientHeight < 60;
      lines = [...lines.slice(-1200), m.line];
      await tick();
      if (stick && consoleEl) consoleEl.scrollTop = consoleEl.scrollHeight;
    }));
    unlisten.push(await on<{ id: string; state: string }>("local-server-state", (m) => {
      const s = servers?.find((x) => x.id === m.id);
      if (!s) return void load();
      s.state = m.state as LocalServer["state"];
      if (m.state === "running") app.toast(`${s.name} is online at ${addr(s)}`, "success");
      if (m.state === "stopped" || m.state === "failed") { delete stats[m.id]; load(); }
    }));
    poll = setInterval(async () => {
      if (servers?.some((s) => live(s.state))) stats = await api.localServerStats().catch(() => stats);
    }, 2000);
  });
  onDestroy(() => {
    clearInterval(poll);
    unlisten.forEach((u) => u());
  });

  const stateChip = (s: string) =>
    s === "running" ? ["green", "Online"] : s === "starting" ? ["amber", "Starting"] : s === "stopping" ? ["amber", "Stopping"]
      : s === "installing" ? ["accent", "Setting up"] : s === "failed" ? ["red", "Setup failed"] : ["red", "Offline"];
  const pct = (a: number, b: number) => (b > 0 ? Math.min(100, (a / b) * 100) : 0);
  const gb = (mb: number) => (mb / 1024).toFixed(mb % 1024 ? 1 : 0);
  const BOOL = /^(true|false)$/;
</script>

{#if servers === null}
  <div class="hgrid"><div class="skeleton" style="height:300px"></div><div class="skeleton" style="height:400px"></div></div>
{:else if !servers.length}
  <div class="intro glass" in:fly={{ y: 16, duration: 500 }}>
    <div class="cicon"><Icon name="cpu" size={32} /></div>
    <h2>Host a server on this PC</h2>
    <p class="muted">Pick Vanilla, Paper, Purpur, Fabric, Quilt, Forge or NeoForge. The launcher downloads the server from its official source, gets the right Java, and runs it here. Friends on your network can join, and so can you with one click.</p>
    <button class="btn primary lg" onclick={() => (creating = true)}><Icon name="plus" size={17} /> New server</button>
  </div>
{:else}
  <div class="hgrid">
    <div class="slist">
      <button class="btn primary" onclick={() => (creating = true)}><Icon name="plus" size={15} /> New server</button>
      {#each servers as s, i (s.id)}
        {@const [cls, label] = stateChip(s.state)}
        {@const st = stats[s.id]}
        <button class="scard card hover" class:on={selId === s.id} in:fly={{ x: -14, duration: 400, delay: i * 60 }} onclick={() => select(s.id)}>
          <div class="row">
            <span class="dot" class:on={cls === "green"} class:warn={cls === "amber" || cls === "accent"} class:off={cls === "red"}></span>
            <h3 class="clamp-1" style="flex:1">{s.name}</h3>
            <span class="chip {cls}">{label}</span>
          </div>
          <div class="dim small clamp-1">{KIND_LABEL[s.kind]} {s.mc_version} · <span class="mono">{addr(s)}</span></div>
          {#if st}
            <div class="mini"><div><span class="dim">RAM</span><div class="bar"><div style="width:{pct(st.memory, s.memory_mb * 1048576)}%"></div></div></div><div><span class="dim">CPU</span><div class="bar"><div style="width:{Math.min(100, st.cpu)}%"></div></div></div></div>
          {/if}
        </button>
      {/each}
    </div>

    {#if sel}
      {@const [cls, label] = stateChip(sel.state)}
      {@const st = stats[sel.id]}
      <div class="detail glass" in:fade={{ duration: 250 }}>
        <div class="dhead">
          <div style="min-width:0;flex:1">
            <div class="row"><h2 class="clamp-1">{sel.name}</h2><span class="chip {cls}">{label}</span></div>
            <div class="dim small" style="margin-top:4px">{KIND_LABEL[sel.kind]} {sel.mc_version}{sel.loader_version ? ` · ${MODDED.includes(sel.kind) ? "loader" : "build"} ${sel.loader_version}` : ""}{sel.java_major ? ` · Java ${sel.java_major}+` : ""}</div>
          </div>
          <div class="row" style="gap:6px">
            {#if sel.state === "failed"}
              <button class="btn primary sm" onclick={() => act(() => api.reinstallLocalServer(sel.id))}><Icon name="refresh" size={14} /> Retry setup</button>
            {:else}
              <button class="btn play sm" disabled={sel.state !== "stopped"} onclick={() => act(() => api.startLocalServer(sel.id))}><Icon name="power" size={14} /> Start</button>
              <button class="btn danger sm" disabled={sel.state !== "running" && sel.state !== "starting"} onclick={() => act(() => api.stopLocalServer(sel.id))}><Icon name="stop" size={14} /> Stop</button>
              {#if sel.state === "stopping" || sel.state === "starting"}<button class="btn danger sm" onclick={() => act(() => api.stopLocalServer(sel.id, true))}>Kill</button>{/if}
            {/if}
          </div>
        </div>

        <div class="stats">
          <div class="stat"><Icon name="memory" size={16} /><div><div class="dim small">Memory</div><b>{st ? bytes(st.memory) : "—"}</b><span class="dim small"> / {gb(sel.memory_mb)} GB</span></div><div class="ring" style="--p:{st ? pct(st.memory, sel.memory_mb * 1048576) : 0}"></div></div>
          <div class="stat"><Icon name="cpu" size={16} /><div><div class="dim small">CPU</div><b>{st ? st.cpu.toFixed(1) : "—"}%</b></div><div class="ring" style="--p:{st ? Math.min(100, st.cpu) : 0}"></div></div>
          <div class="stat"><Icon name="refresh" size={16} /><div><div class="dim small">Uptime</div><b>{st ? uptime(st.uptime * 1000) : "—"}</b></div></div>
          <div class="stat addr"><Icon name="globe" size={16} /><div style="min-width:0">
            <div class="dim small">This PC · <span class="mono">{addr(sel)}</span></div>
            <div class="small">{#if lan}Your network · <button class="copy mono" title="Copy" onclick={() => { navigator.clipboard?.writeText(addr(sel, lan!)); app.toast("Address copied", "success"); }}>{addr(sel, lan)}</button>{:else}<span class="dim">No network address</span>{/if}</div>
          </div></div>
        </div>

        <div class="row" style="margin:4px 0 12px;flex-wrap:wrap">
          <div class="seg">
            <button class:on={tab === "console"} onclick={() => (tab = "console")}><Icon name="terminal" size={14} /> Console</button>
            <button class:on={tab === "properties"} onclick={() => (tab = "properties")}><Icon name="settings" size={14} /> {sel.kind === "velocity" ? "velocity.toml" : sel.kind === "bungeecord" ? "config.yml" : "Properties"}</button>
            <button class:on={tab === "content"} onclick={() => (tab = "content")}><Icon name="layers" size={14} /> {MODDED.includes(sel.kind) ? "Mods" : PLUGINS.includes(sel.kind) ? "Plugins" : "Datapacks"}</button>
            <button class:on={tab === "settings"} onclick={() => (tab = "settings")}><Icon name="key" size={14} /> Settings</button>
          </div>
          <span class="spacer"></span>
          <button class="btn sm play" disabled={sel.state === "installing" || sel.state === "failed"} onclick={() => (joinFor = sel)}><Icon name="play" size={13} fill /> Play on this server</button>
          <button class="btn sm" onclick={() => act(() => api.openLocalServerFolder(sel.id))}><Icon name="folder" size={14} /> Folder</button>
        </div>

        {#if tab === "console"}
          <div class="console mono" bind:this={consoleEl}>
            {#each lines as l}<div class="line" class:me={l.startsWith("> ")}>{@html ansi(l)}</div>{:else}<div class="dim">{sel.state === "stopped" ? "Press Start to run the server." : "Waiting for output…"}</div>{/each}
          </div>
          <div class="cmd">
            <span class="mono prompt">&gt;</span>
            <input class="input mono" placeholder={sel.state === "running" || sel.state === "starting" ? "Type a command, e.g. op YourName (↑ for history)" : "Server offline"} bind:value={cmd} onkeydown={histKey} disabled={sel.state !== "running" && sel.state !== "starting"} />
            <button class="btn primary icon" aria-label="Send" onclick={send} disabled={sel.state !== "running" && sel.state !== "starting"}><Icon name="send" size={15} /></button>
          </div>
        {:else if tab === "properties" && PROXY.includes(sel.kind)}
          {#if cfgText === undefined}
            <div class="skeleton" style="height:240px"></div>
          {:else if cfgText === null}
            <div class="dim" style="padding:14px">{sel.kind === "velocity" ? "velocity.toml" : "config.yml"} is created the first time the proxy starts. Start it once, stop it, then add your servers here.</div>
          {:else}
            <div class="row" style="margin-bottom:10px;gap:8px">
              <span class="dim small">{sel.kind === "velocity" ? "List your servers under [servers] and the join order in try = [...]." : "List your servers under servers: and the join order in priorities:."} The port is set in Settings.</span>
              <span class="spacer"></span>
              <button class="btn primary sm" disabled={savingCfg} onclick={saveCfg}>{#if savingCfg}<div class="spin"></div>{:else}<Icon name="check" size={14} />{/if} Save</button>
            </div>
            <textarea class="input mono cfg" spellcheck="false" bind:value={cfgText}></textarea>
          {/if}
        {:else if tab === "properties"}
          {#if props === null}
            <div class="skeleton" style="height:240px"></div>
          {:else if !props.length}
            <div class="dim" style="padding:14px">server.properties is created the first time the server starts.</div>
          {:else}
            <div class="row" style="margin-bottom:10px;gap:8px">
              <input class="input" style="max-width:260px" placeholder="Filter properties" bind:value={propFilter} />
              <span class="spacer"></span>
              <button class="btn primary sm" disabled={savingProps} onclick={saveProps}>{#if savingProps}<div class="spin"></div>{:else}<Icon name="check" size={14} />{/if} Save</button>
            </div>
            <div class="props">
              {#each props as p, i (p[0])}
                {#if !propFilter || p[0].includes(propFilter.toLowerCase())}
                  <label class="prop">
                    <span class="mono small">{p[0]}</span>
                    {#if BOOL.test(p[1])}
                      <input type="checkbox" checked={p[1] === "true"} onchange={(e) => (props![i][1] = String(e.currentTarget.checked))} />
                    {:else}
                      <input class="input sm" bind:value={props[i][1]} />
                    {/if}
                  </label>
                {/if}
              {/each}
            </div>
          {/if}
        {:else if tab === "content" && PLUGINS.includes(sel.kind)}
          <ServerPlugins target={{ kind: "local", id: sel.id, name: sel.name }} platform={sel.kind as Platform} mc={PROXY.includes(sel.kind) ? "" : sel.mc_version} onfolder={() => act(() => api.openLocalServerFolder(sel.id, "plugins"))} />
          <div class="row" style="gap:8px;margin-top:12px;flex-wrap:wrap">
            <button class="btn sm" onclick={() => act(() => api.openLocalServerFolder(sel.id, "datapacks"))}><Icon name="folder" size={14} /> Datapacks folder</button>
            <button class="btn sm" onclick={() => act(() => api.openLocalServerFolder(sel.id, "world"))}><Icon name="folder" size={14} /> World folder</button>
          </div>
        {:else if tab === "content"}
          <div class="cgrid">
            {#if MODDED.includes(sel.kind)}
              <div class="cbox">
                <h3>Mods</h3>
                <p class="dim small">Players need the same mods. Copy them from the instance you play with — client-only mods (Sodium, Iris, minimaps…) are left out automatically.</p>
                <div class="row" style="gap:8px;flex-wrap:wrap">
                  <button class="btn primary sm" onclick={() => (copyFor = sel)}><Icon name="copy" size={14} /> Copy mods from an instance</button>
                  <button class="btn sm" onclick={() => act(() => api.openLocalServerFolder(sel.id, "mods"))}><Icon name="folder" size={14} /> Mods folder</button>
                  <button class="btn sm" onclick={() => act(() => api.openLocalServerFolder(sel.id, "config"))}><Icon name="folder" size={14} /> Config</button>
                </div>
              </div>
            {/if}
            <div class="cbox">
              <h3>World & datapacks</h3>
              <p class="dim small">Datapacks go in the world's datapacks folder. To use your own map, replace the <span class="mono">world</span> folder while the server is stopped.</p>
              <div class="row" style="gap:8px;flex-wrap:wrap">
                <button class="btn sm" onclick={() => act(() => api.openLocalServerFolder(sel.id, "datapacks"))}><Icon name="folder" size={14} /> Datapacks folder</button>
                <button class="btn sm" onclick={() => act(() => api.openLocalServerFolder(sel.id, "world"))}><Icon name="folder" size={14} /> World folder</button>
                <button class="btn sm" onclick={() => act(() => api.openLocalServerFolder(sel.id, "logs"))}><Icon name="folder" size={14} /> Logs</button>
              </div>
            </div>
          </div>
        {:else}
          <div class="cgrid">
            <div class="cbox">
              <h3>Server</h3>
              <label class="field" style="margin-top:8px">Name<input class="input" bind:value={editName} maxlength="100" /></label>
              <label class="field" style="margin-top:10px">Memory: <b>{gb(editMem)} GB</b><input type="range" min="1024" max="32768" step="256" bind:value={editMem} /></label>
              <label class="field" style="margin-top:10px;width:130px">Port<input class="input" type="number" min="1" max="65535" bind:value={editPort} /></label>
              <div class="row" style="justify-content:flex-end;margin-top:10px"><button class="btn primary sm" onclick={saveSettings}><Icon name="check" size={14} /> Save</button></div>
              {#if live(sel.state)}<p class="dim small">Memory and port changes apply on the next start.</p>{/if}
            </div>
            <div class="cbox">
              <h3>Repair or remove</h3>
              <p class="dim small">Download the server software again (keeps the world and settings), or delete the server and its world for good.</p>
              <div class="row" style="gap:8px;flex-wrap:wrap">
                <button class="btn sm" disabled={sel.state !== "stopped" && sel.state !== "failed"} onclick={() => act(() => api.reinstallLocalServer(sel.id))}><Icon name="refresh" size={14} /> Re-download server</button>
                <button class="btn danger sm" disabled={sel.state !== "stopped" && sel.state !== "failed"} onclick={() => (confirmDelete = sel)}><Icon name="trash" size={14} /> Delete server</button>
              </div>
            </div>
          </div>
        {/if}
      </div>
    {/if}
  </div>
{/if}

{#if creating}
  <NewLocalServer usedPorts={servers?.map((s) => s.port) ?? []} onclose={() => (creating = false)}
    oncreated={async (s) => { await load(); select(s.id); tab = "console"; }} />
{/if}

{#if joinFor}
  {@const j = joinFor}
  <InstancePicker title="Play on {j.name}" subtitle="Choose the instance to join {addr(j)} with."
    versions={PROXY.includes(j.kind) ? [] : [j.mc_version]} loaders={MODDED.includes(j.kind) ? [j.kind] : []}
    createPreset={PROXY.includes(j.kind) ? undefined : { name: `${KIND_LABEL[j.kind]} ${j.mc_version}`, version: j.mc_version, loader: MODDED.includes(j.kind) ? j.kind : undefined }}
    onclose={() => (joinFor = null)}
    onpick={(inst) => { const a = addr(j); joinFor = null; app.launch(inst, a); }} />
{/if}

{#if copyFor}
  {@const c = copyFor}
  <InstancePicker title="Copy mods to {c.name}" subtitle="Pick the instance whose mods the server should use."
    versions={[c.mc_version]} loaders={[c.kind]} onclose={() => (copyFor = null)}
    onpick={(inst) => copyMods(c, inst.id)} />
{/if}

{#if confirmDelete}
  {@const d = confirmDelete}
  <Modal title="Delete {d.name}?" width={420} onclose={() => (confirmDelete = null)}>
    <p class="muted">The server, its world and its settings are deleted from this computer. This can't be undone.</p>
    {#snippet footer()}
      <button class="btn ghost" onclick={() => (confirmDelete = null)}>Cancel</button>
      <button class="btn danger" onclick={() => del(d)}><Icon name="trash" size={14} /> Delete</button>
    {/snippet}
  </Modal>
{/if}

<style>
  .intro { max-width: 580px; margin: 40px auto; padding: 36px; display: grid; justify-items: center; gap: 14px; text-align: center; }
  .intro p { line-height: 1.6; }
  .cicon { width: 76px; height: 76px; border-radius: 22px; display: grid; place-items: center; background: var(--grad); box-shadow: 0 12px 36px rgba(91, 140, 255, 0.45); animation: bob 4s ease-in-out infinite; }
  @keyframes bob { 50% { transform: translateY(-5px); } }
  .hgrid { display: grid; grid-template-columns: 280px 1fr; gap: 18px; align-items: start; }
  .slist { display: grid; gap: 10px; }
  .scard { padding: 14px; display: grid; gap: 8px; text-align: left; color: var(--text); cursor: pointer; font: inherit; }
  .scard.on { border-color: rgba(91, 140, 255, 0.6); background: rgba(91, 140, 255, 0.1); }
  .small { font-size: 12px; }
  .mini { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; font-size: 11px; }
  .bar { height: 5px; margin-top: 4px; border-radius: 4px; background: rgba(255, 255, 255, 0.08); overflow: hidden; }
  .bar div { height: 100%; background: var(--grad); transition: width 0.6s var(--ease); }
  .detail { padding: 20px; min-width: 0; }
  .dhead { display: flex; gap: 14px; align-items: center; flex-wrap: wrap; margin-bottom: 16px; }
  .stats { display: grid; grid-template-columns: repeat(auto-fit, minmax(175px, 1fr)); gap: 10px; margin-bottom: 14px; }
  .stat { position: relative; display: flex; align-items: center; gap: 10px; padding: 12px 50px 12px 14px; white-space: nowrap; border-radius: 12px; background: rgba(0, 0, 0, 0.2); border: 1px solid var(--border); color: var(--text-2); overflow: hidden; }
  .stat.addr { padding-right: 14px; white-space: normal; grid-column: span 2; }
  @media (max-width: 900px) { .stat.addr { grid-column: auto; } }
  .stat b { color: var(--text); font-size: 15px; }
  .ring { position: absolute; right: 10px; width: 30px; height: 30px; border-radius: 50%; background: conic-gradient(var(--accent) calc(var(--p) * 1%), rgba(255, 255, 255, 0.08) 0); mask: radial-gradient(circle, transparent 55%, black 57%); transition: background 0.6s; }
  .copy { border: 0; background: none; padding: 0; color: var(--accent); font-size: 12px; cursor: pointer; }
  .console { height: 340px; overflow-y: auto; padding: 12px 14px; border-radius: 12px 12px 0 0; background: #05070e; border: 1px solid var(--border); border-bottom: 0; font-size: 12.5px; line-height: 1.55; user-select: text; white-space: pre-wrap; word-break: break-word; }
  .line { animation: lin 0.25s ease-out; }
  .line.me { color: var(--green); }
  @keyframes lin { from { opacity: 0; transform: translateY(3px); } }
  .cmd { display: flex; align-items: center; gap: 8px; padding: 8px; border-radius: 0 0 12px 12px; background: #080b15; border: 1px solid var(--border); }
  .cmd .input { background: transparent; border-color: transparent; }
  .cmd .input:focus { box-shadow: none; border-color: transparent; }
  .prompt { color: var(--green); font-weight: 700; padding-left: 6px; }
  .cfg { width: 100%; height: 360px; padding: 12px 14px; font-size: 12.5px; line-height: 1.5; resize: vertical; white-space: pre; }
  .props { display: grid; grid-template-columns: repeat(auto-fill, minmax(280px, 1fr)); gap: 6px; max-height: 420px; overflow-y: auto; padding: 2px; }
  .prop { display: flex; align-items: center; gap: 10px; padding: 6px 8px 6px 12px; min-height: 42px; border-radius: 9px; background: var(--surface); border: 1px solid transparent; }
  .prop:hover { border-color: var(--border); }
  .prop span { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; color: var(--text-2); }
  .prop .input { width: 150px; height: 30px; font-size: 12.5px; }
  .prop input[type="checkbox"] { accent-color: var(--accent); width: 16px; height: 16px; }
  .cgrid { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; }
  .cbox { padding: 16px; border-radius: 12px; background: rgba(0, 0, 0, 0.2); border: 1px solid var(--border); display: grid; gap: 8px; align-content: start; }
  .cbox p { margin: 0; line-height: 1.55; }
  input[type="range"] { width: 100%; accent-color: var(--accent); margin-top: 8px; }
  @media (max-width: 1150px) { .hgrid { grid-template-columns: 1fr; } .cgrid { grid-template-columns: 1fr; } }
</style>
