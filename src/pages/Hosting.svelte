<script lang="ts">
  import { onMount, onDestroy, tick } from "svelte";
  import { fly, fade } from "svelte/transition";
  import { app } from "../lib/app.svelte";
  import { api, on, openUrl, type PanelStatus } from "../lib/bridge";
  import { submitServerLink } from "../lib/pn";
  import { bytes, uptime, ansi, ago } from "../lib/format";
  import Icon from "../components/Icon.svelte";
  import Modal from "../components/Modal.svelte";
  import InstancePicker from "../components/InstancePicker.svelte";
  import LocalServers from "../components/LocalServers.svelte";
  import ServerPlugins from "../components/ServerPlugins.svelte";
  import { detectPanelServer, type Platform } from "../lib/plugins";

  interface PServer {
    identifier: string;
    name: string;
    description?: string;
    node?: string;
    status?: string | null;
    is_suspended?: boolean;
    limits: { memory: number; disk: number; cpu: number };
    relationships?: { allocations?: { data: { attributes: { ip: string; ip_alias?: string | null; port: number; is_default: boolean } }[] } };
  }
  interface Res { current_state: string; resources: { memory_bytes: number; cpu_absolute: number; disk_bytes: number; network_rx_bytes: number; network_tx_bytes: number; uptime: number } }

  let mode = $state<"panel" | "local">((() => { try { return localStorage.getItem("hosting-mode") === "local" ? "local" : "panel"; } catch { return "panel"; } })());
  function setMode(m: "panel" | "local") {
    mode = m;
    try { localStorage.setItem("hosting-mode", m); } catch {}
  }
  let status = $state<PanelStatus | null>(null);
  let connecting = $state(false);
  let servers = $state<PServer[] | null>(null);
  let res = $state<Record<string, Res>>({});
  let selId = $state<string | null>(null);
  let tab = $state<"console" | "files" | "backups" | "plugins">("console");
  let detected = $state<{ id: string; platform: Platform | null; mc: string } | null>(null);
  let lines = $state<string[]>([]);
  let cmd = $state("");
  let consoleEl = $state<HTMLDivElement>();
  let consoleState = $state<"connecting" | "live" | "closed">("closed");
  let history: string[] = [];
  let hIdx = -1;
  let dir = $state("/");
  let files = $state<any[] | null>(null);
  let backups = $state<any[] | null>(null);
  let confirmPower = $state<{ signal: string; s: PServer } | null>(null);
  let joinFor = $state<PServer | null>(null);
  let poll: ReturnType<typeof setInterval>;
  let unlisten: (() => void) | undefined;

  const sel = $derived(servers?.find((s) => s.identifier === selId) ?? null);
  const selRes = $derived(selId ? res[selId] : undefined);

  function addrOf(s: PServer) {
    const a = s.relationships?.allocations?.data.find((x) => x.attributes.is_default)?.attributes ?? s.relationships?.allocations?.data[0]?.attributes;
    if (!a) return "";
    const host = a.ip_alias || a.ip;
    return a.port === 25565 ? host : `${host}:${a.port}`;
  }

  async function panelCall<T>(method: string, path: string, body?: unknown): Promise<T> {
    try {
      return await api.panel<T>(method, path, body);
    } catch (e) {
      if (String(e).includes("Not connected to the game panel")) {
        // Session ended — sign in again silently through Planet Nation SSO.
        await api.panelConnect();
        return api.panel<T>(method, path, body);
      }
      throw e;
    }
  }

  async function connect() {
    connecting = true;
    try {
      await api.panelConnect();
      status = await api.panelStatus();
      await loadServers();
    } catch (e) {
      app.error(e);
    } finally {
      connecting = false;
    }
  }

  async function loadServers() {
    try {
      const r = await panelCall<{ data: { attributes: PServer }[] }>("GET", "/api/client?include=allocations");
      servers = r.data.map((d) => d.attributes);
      if (!selId && servers.length) select(servers[0].identifier);
      refreshRes();
    } catch (e) {
      app.error(e);
      servers = [];
    }
  }

  async function refreshRes() {
    for (const s of servers ?? []) {
      panelCall<{ attributes: Res }>("GET", `/api/client/servers/${s.identifier}/resources`)
        .then((r) => (res[s.identifier] = r.attributes))
        .catch(() => {});
    }
  }

  async function select(id: string) {
    if (selId && selId !== id) api.consoleClose(selId).catch(() => {});
    selId = id;
    lines = [];
    dir = "/";
    files = null;
    backups = null;
    consoleState = "connecting";
    api.consoleOpen(id).then(() => (consoleState = "live")).catch((e) => { consoleState = "closed"; lines = [...lines, `\x1b[31m${e}\x1b[0m`]; });
    if (tab === "files") loadFiles();
    if (tab === "backups") loadBackups();
    detected = null;
    detectPanelServer(id).then((d) => { if (selId === id) detected = { id, ...d }; }).catch(() => { if (selId === id) detected = { id, platform: null, mc: "" }; });
  }

  async function power(signal: string, s: PServer) {
    confirmPower = null;
    try {
      await panelCall("POST", `/api/client/servers/${s.identifier}/power`, { signal });
      app.toast(`${signal[0].toUpperCase() + signal.slice(1)} sent to ${s.name}`, "success");
      setTimeout(refreshRes, 1500);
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
    try {
      await api.consoleSend(selId, c);
    } catch (e) {
      app.error(e);
    }
  }
  function histKey(e: KeyboardEvent) {
    if (e.key === "Enter") return send();
    if (e.key === "ArrowUp" && history.length) { hIdx = Math.min(hIdx + 1, history.length - 1); cmd = history[hIdx]; e.preventDefault(); }
    if (e.key === "ArrowDown") { hIdx = Math.max(hIdx - 1, -1); cmd = hIdx < 0 ? "" : history[hIdx]; e.preventDefault(); }
  }

  async function loadFiles() {
    if (!selId) return;
    files = null;
    try {
      const r = await panelCall<{ data: { attributes: any }[] }>("GET", `/api/client/servers/${selId}/files/list?directory=${encodeURIComponent(dir)}`);
      files = r.data.map((d) => d.attributes).sort((a, b) => Number(a.is_file) - Number(b.is_file) || a.name.localeCompare(b.name));
    } catch (e) {
      app.error(e);
      files = [];
    }
  }
  function cd(name: string) {
    dir = name === ".." ? dir.replace(/[^/]+\/?$/, "") || "/" : `${dir.replace(/\/$/, "")}/${name}`;
    loadFiles();
  }
  async function downloadFile(name: string) {
    try {
      const r = await panelCall<{ attributes: { url: string } }>("GET", `/api/client/servers/${selId}/files/download?file=${encodeURIComponent(`${dir.replace(/\/$/, "")}/${name}`)}`);
      openUrl(r.attributes.url);
    } catch (e) {
      app.error(e);
    }
  }

  async function loadBackups() {
    if (!selId) return;
    backups = null;
    try {
      const r = await panelCall<{ data: { attributes: any }[] }>("GET", `/api/client/servers/${selId}/backups`);
      backups = r.data.map((d) => d.attributes);
    } catch (e) {
      app.error(e);
      backups = [];
    }
  }
  async function createBackup() {
    try {
      await panelCall("POST", `/api/client/servers/${selId}/backups`, { name: `Launcher backup ${new Date().toLocaleString()}` });
      app.toast("Backup started", "success");
      setTimeout(loadBackups, 1200);
    } catch (e) {
      app.error(e);
    }
  }
  async function downloadBackup(uuid: string) {
    try {
      const r = await panelCall<{ attributes: { url: string } }>("GET", `/api/client/servers/${selId}/backups/${uuid}/download`);
      openUrl(r.attributes.url);
    } catch (e) {
      app.error(e);
    }
  }

  $effect(() => {
    if (tab === "files" && files === null && selId) loadFiles();
    if (tab === "backups" && backups === null && selId) loadBackups();
  });

  onMount(async () => {
    status = await api.panelStatus().catch(() => null);
    if (status?.connected) loadServers();
    unlisten = await on<{ server: string; event: string; args: any[] }>("panel-console", async (m) => {
      if (m.server !== selId) return;
      if (m.event === "console output" || m.event === "install output" || m.event === "daemon message") {
        lines = [...lines.slice(-600), String(m.args[0] ?? "")];
        const stick = consoleEl && consoleEl.scrollHeight - consoleEl.scrollTop - consoleEl.clientHeight < 60;
        await tick();
        if (stick && consoleEl) consoleEl.scrollTop = consoleEl.scrollHeight;
      } else if (m.event === "stats") {
        try {
          const st = JSON.parse(m.args[0]);
          res[m.server] = { current_state: st.state, resources: { memory_bytes: st.memory_bytes, cpu_absolute: st.cpu_absolute, disk_bytes: st.disk_bytes, network_rx_bytes: st.network?.rx_bytes, network_tx_bytes: st.network?.tx_bytes, uptime: st.uptime } };
        } catch {}
      } else if (m.event === "status") {
        if (res[m.server]) res[m.server].current_state = m.args[0];
      } else if (m.event === "auth success") {
        consoleState = "live";
      } else if (m.event === "closed") {
        consoleState = "closed";
      }
    });
    poll = setInterval(() => { if (status?.connected) refreshRes(); }, 15000);
  });
  onDestroy(() => {
    clearInterval(poll);
    unlisten?.();
    if (selId) api.consoleClose(selId).catch(() => {});
  });

  const stateChip = (s?: string) =>
    s === "running" ? ["green", "Online"] : s === "starting" ? ["amber", "Starting"] : s === "stopping" ? ["amber", "Stopping"] : ["red", "Offline"];
  const pct = (a: number, b: number) => (b > 0 ? Math.min(100, (a / b) * 100) : 0);
</script>

<div class="page">
  <div class="page-head">
    <div>
      <h1>Game Hosting</h1>
      <p class="muted">{mode === "panel" ? "Control your Planet Nation game servers — signed in through your Planet Nation account, no API keys." : "Run Minecraft servers on this computer — server software straight from the official sources."}</p>
    </div>
    <span class="spacer"></span>
    <div class="seg">
      <button class:on={mode === "panel"} onclick={() => setMode("panel")}><Icon name="hosting" size={14} /> Planet Nation</button>
      <button class:on={mode === "local"} onclick={() => setMode("local")}><Icon name="cpu" size={14} /> This PC</button>
    </div>
    {#if mode === "panel" && status?.connected}
      <span class="chip green"><span class="dot on"></span>{status.account?.username ?? "Connected"}</span>
      <button class="btn sm" onclick={() => openUrl(status!.url)}><Icon name="external" size={14} /> Open panel</button>
    {/if}
  </div>

  {#if mode === "local"}
    <LocalServers />
  {:else if !status}
    <div class="skeleton" style="height:240px"></div>
  {:else if !status.connected}
    <div class="connect glass" in:fly={{ y: 16, duration: 500 }}>
      <div class="cicon"><Icon name="hosting" size={34} /></div>
      <h2>Connect to the Game Panel</h2>
      <p class="muted">The panel signs you in with Planet Nation, just like the website. Nothing is saved on this computer — the panel session lives in memory and ends when you close the launcher.</p>
      <button class="btn primary lg" disabled={connecting} onclick={connect}>
        {#if connecting}<div class="spin"></div> Connecting…{:else}<Icon name="key" size={17} /> Connect with Planet Nation{/if}
      </button>
    </div>
  {:else if servers === null}
    <div class="hgrid"><div class="skeleton" style="height:400px"></div><div class="skeleton" style="height:400px"></div></div>
  {:else if !servers.length}
    <div class="empty"><div class="big">🖥️</div><h2>No servers on your panel account</h2><p>Servers you own or are a sub-user on will show up here.</p></div>
  {:else}
    <div class="hgrid">
      <div class="slist">
        {#each servers as s, i (s.identifier)}
          {@const r = res[s.identifier]}
          {@const [cls, label] = stateChip(r?.current_state)}
          <button class="scard card hover" class:on={selId === s.identifier} in:fly={{ x: -14, duration: 400, delay: i * 60 }} onclick={() => select(s.identifier)}>
            <div class="row">
              <span class="dot" class:on={cls === "green"} class:warn={cls === "amber"} class:off={cls === "red"}></span>
              <h3 class="clamp-1" style="flex:1">{s.name}</h3>
              <span class="chip {cls}">{label}</span>
            </div>
            <div class="dim mono small clamp-1">{addrOf(s)}</div>
            {#if r}
              <div class="mini">
                <div><span class="dim">CPU</span><div class="bar"><div style="width:{pct(r.resources.cpu_absolute, s.limits.cpu || 100)}%"></div></div></div>
                <div><span class="dim">RAM</span><div class="bar"><div style="width:{pct(r.resources.memory_bytes, s.limits.memory * 1048576)}%"></div></div></div>
              </div>
            {/if}
          </button>
        {/each}
      </div>

      {#if sel}
        {@const r = selRes}
        {@const [cls, label] = stateChip(r?.current_state)}
        <div class="detail glass" in:fade={{ duration: 250 }}>
          <div class="dhead">
            <div style="min-width:0;flex:1">
              <div class="row"><h2 class="clamp-1">{sel.name}</h2><span class="chip {cls}">{label}</span></div>
              <div class="dim mono small" style="margin-top:4px">{addrOf(sel)} · {sel.node ?? ""}</div>
            </div>
            <div class="row" style="gap:6px">
              <button class="btn play sm" disabled={r?.current_state === "running" || r?.current_state === "starting"} onclick={() => power("start", sel)}><Icon name="power" size={14} /> Start</button>
              <button class="btn sm" onclick={() => (confirmPower = { signal: "restart", s: sel })}><Icon name="restart" size={14} /> Restart</button>
              <button class="btn danger sm" disabled={r?.current_state === "offline"} onclick={() => (confirmPower = { signal: "stop", s: sel })}><Icon name="stop" size={14} /> Stop</button>
              {#if r?.current_state === "stopping"}<button class="btn danger sm" onclick={() => (confirmPower = { signal: "kill", s: sel })}>Kill</button>{/if}
            </div>
          </div>

          <div class="stats">
            <div class="stat"><Icon name="cpu" size={16} /><div><div class="dim small">CPU</div><b>{r ? r.resources.cpu_absolute.toFixed(1) : "—"}%</b><span class="dim small"> / {sel.limits.cpu || "∞"}%</span></div><div class="ring" style="--p:{r ? pct(r.resources.cpu_absolute, sel.limits.cpu || 100) : 0}"></div></div>
            <div class="stat"><Icon name="memory" size={16} /><div><div class="dim small">Memory</div><b>{bytes(r?.resources.memory_bytes)}</b><span class="dim small"> / {sel.limits.memory ? bytes(sel.limits.memory * 1048576) : "∞"}</span></div><div class="ring" style="--p:{r ? pct(r.resources.memory_bytes, sel.limits.memory * 1048576) : 0}"></div></div>
            <div class="stat"><Icon name="disk" size={16} /><div><div class="dim small">Disk</div><b>{bytes(r?.resources.disk_bytes)}</b><span class="dim small"> / {sel.limits.disk ? bytes(sel.limits.disk * 1048576) : "∞"}</span></div><div class="ring" style="--p:{r ? pct(r.resources.disk_bytes, sel.limits.disk * 1048576) : 0}"></div></div>
            <div class="stat"><Icon name="refresh" size={16} /><div><div class="dim small">Uptime</div><b>{r?.current_state === "running" ? uptime(r.resources.uptime) : "—"}</b></div></div>
          </div>

          <div class="row" style="margin:4px 0 12px;flex-wrap:wrap">
            <div class="seg">
              <button class:on={tab === "console"} onclick={() => (tab = "console")}><Icon name="terminal" size={14} /> Console</button>
              <button class:on={tab === "files"} onclick={() => (tab = "files")}><Icon name="folder" size={14} /> Files</button>
              <button class:on={tab === "backups"} onclick={() => (tab = "backups")}><Icon name="archive" size={14} /> Backups</button>
              <button class:on={tab === "plugins"} onclick={() => (tab = "plugins")}><Icon name="layers" size={14} /> Plugins</button>
            </div>
            <span class="spacer"></span>
            <button class="btn sm play" onclick={() => (joinFor = sel)}><Icon name="play" size={13} fill /> Play on this server</button>
            <button class="btn sm" onclick={() => openUrl(submitServerLink({ name: sel.name, edition: "java", address: addrOf(sel) }))}><Icon name="servers" size={14} /> List on Planet Nation</button>
          </div>

          {#if tab === "console"}
            <div class="console mono" bind:this={consoleEl}>
              {#if consoleState === "connecting"}<div class="dim">Connecting to console…</div>{/if}
              {#each lines as l}<div class="line">{@html ansi(l)}</div>{/each}
              {#if consoleState === "closed" && lines.length}<div class="dim">— console disconnected —</div>{/if}
            </div>
            <div class="cmd">
              <span class="mono prompt">&gt;</span>
              <input class="input mono" placeholder={consoleState === "live" ? "Type a command (↑ for history)" : "Console offline"} bind:value={cmd} onkeydown={histKey} disabled={consoleState !== "live"} />
              <button class="btn primary icon" aria-label="Send" onclick={send} disabled={consoleState !== "live"}><Icon name="send" size={15} /></button>
            </div>
          {:else if tab === "files"}
            <div class="fbar row"><Icon name="folder" size={15} /><span class="mono small">{dir}</span><span class="spacer"></span><button class="btn ghost sm icon" aria-label="Refresh" onclick={loadFiles}><Icon name="refresh" size={14} /></button></div>
            <div class="flist">
              {#if dir !== "/"}<button class="frow" onclick={() => cd("..")}><Icon name="up" size={15} /> ..</button>{/if}
              {#if files === null}
                {#each Array(5) as _}<div class="skeleton" style="height:36px;border-radius:8px"></div>{/each}
              {:else}
                {#each files as f (f.name)}
                  <div class="frow">
                    {#if f.is_file}
                      <Icon name="file" size={15} /><span class="clamp-1" style="flex:1">{f.name}</span>
                      <span class="dim small">{bytes(f.size)}</span>
                      <button class="btn ghost sm icon" aria-label="Download {f.name}" onclick={() => downloadFile(f.name)}><Icon name="download" size={14} /></button>
                    {:else}
                      <button class="fdir" onclick={() => cd(f.name)}><Icon name="folder" size={15} /><span class="clamp-1">{f.name}</span></button>
                    {/if}
                  </div>
                {:else}
                  <div class="dim" style="padding:14px">Empty folder.</div>
                {/each}
              {/if}
            </div>
          {:else if tab === "plugins"}
            {#if detected?.id === sel.identifier}
              {#if detected.platform === null}<div class="dim small" style="margin-bottom:8px">Couldn't tell this server's software — plugins need Paper, Purpur, Spigot, Bukkit or Folia. Pick the right one in the plugin browser.</div>{/if}
              <ServerPlugins target={{ kind: "panel", id: sel.identifier, name: sel.name }} platform={detected.platform ?? "paper"} mc={detected.mc} />
            {:else}
              <div class="skeleton" style="height:200px"></div>
            {/if}
          {:else}
            <div class="row" style="margin-bottom:10px"><span class="dim small">Backups are stored by the panel.</span><span class="spacer"></span><button class="btn primary sm" onclick={createBackup}><Icon name="plus" size={14} /> Create backup</button></div>
            <div class="flist">
              {#if backups === null}
                {#each Array(3) as _}<div class="skeleton" style="height:44px;border-radius:8px"></div>{/each}
              {:else}
                {#each backups as b (b.uuid)}
                  <div class="frow">
                    <Icon name="archive" size={15} />
                    <div style="flex:1;min-width:0"><div class="clamp-1">{b.name}</div><div class="dim small">{ago(b.created_at)} · {bytes(b.bytes)}</div></div>
                    {#if !b.completed_at}<span class="chip amber">In progress</span>{:else if !b.is_successful}<span class="chip red">Failed</span>{:else}<button class="btn ghost sm icon" aria-label="Download backup" onclick={() => downloadBackup(b.uuid)}><Icon name="download" size={14} /></button>{/if}
                  </div>
                {:else}
                  <div class="dim" style="padding:14px">No backups yet.</div>
                {/each}
              {/if}
            </div>
          {/if}
        </div>
      {/if}
    </div>
  {/if}
</div>

{#if confirmPower}
  {@const c = confirmPower}
  <Modal title="{c.signal[0].toUpperCase() + c.signal.slice(1)} {c.s.name}?" width={420} onclose={() => (confirmPower = null)}>
    <p class="muted">
      {#if c.signal === "kill"}Killing stops the server immediately without saving. Only use it if it's stuck.{:else}Players on the server will be disconnected.{/if}
    </p>
    {#snippet footer()}
      <button class="btn ghost" onclick={() => (confirmPower = null)}>Cancel</button>
      <button class="btn {c.signal === 'restart' ? 'primary' : 'danger'}" onclick={() => power(c.signal, c.s)}>{c.signal[0].toUpperCase() + c.signal.slice(1)}</button>
    {/snippet}
  </Modal>
{/if}

{#if joinFor}
  {@const j = joinFor}
  <InstancePicker title="Play on {j.name}" subtitle="Choose the instance to join {addrOf(j)} with." onclose={() => (joinFor = null)}
    onpick={(inst) => { const addr = addrOf(j); joinFor = null; app.launch(inst, addr); }} />
{/if}

<style>
  .connect { max-width: 560px; margin: 40px auto; padding: 36px; display: grid; justify-items: center; gap: 14px; text-align: center; }
  .cicon { width: 76px; height: 76px; border-radius: 22px; display: grid; place-items: center; background: var(--grad); box-shadow: 0 12px 36px rgba(91, 140, 255, 0.45); animation: bob 4s ease-in-out infinite; }
  @keyframes bob { 50% { transform: translateY(-5px); } }
  .connect p { line-height: 1.6; }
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
  .stat b { color: var(--text); font-size: 15px; }
  .ring { position: absolute; right: 10px; width: 30px; height: 30px; border-radius: 50%; background: conic-gradient(var(--accent) calc(var(--p) * 1%), rgba(255, 255, 255, 0.08) 0); mask: radial-gradient(circle, transparent 55%, black 57%); transition: background 0.6s; }
  .console { height: 340px; overflow-y: auto; padding: 12px 14px; border-radius: 12px 12px 0 0; background: #05070e; border: 1px solid var(--border); border-bottom: 0; font-size: 12.5px; line-height: 1.55; user-select: text; white-space: pre-wrap; word-break: break-word; }
  .line { animation: lin 0.25s ease-out; }
  @keyframes lin { from { opacity: 0; transform: translateY(3px); } }
  .cmd { display: flex; align-items: center; gap: 8px; padding: 8px; border-radius: 0 0 12px 12px; background: #080b15; border: 1px solid var(--border); }
  .cmd .input { background: transparent; border-color: transparent; }
  .cmd .input:focus { box-shadow: none; border-color: transparent; }
  .prompt { color: var(--green); font-weight: 700; padding-left: 6px; }
  .fbar { padding: 8px 10px; border-radius: 10px; background: rgba(0, 0, 0, 0.2); margin-bottom: 8px; color: var(--text-2); }
  .flist { display: grid; gap: 4px; max-height: 380px; overflow-y: auto; }
  .frow { display: flex; align-items: center; gap: 10px; padding: 6px 8px 6px 12px; min-height: 38px; border-radius: 9px; background: var(--surface); border: 1px solid transparent; color: var(--text); font: inherit; text-align: left; cursor: default; }
  button.frow { cursor: pointer; }
  .frow:hover { border-color: var(--border); }
  .fdir { flex: 1; display: flex; align-items: center; gap: 10px; border: 0; background: none; color: var(--text); font: inherit; cursor: pointer; padding: 0; text-align: left; }
  .fdir :global(svg) { color: #9db7ff; }
  @media (max-width: 1150px) { .hgrid { grid-template-columns: 1fr; } }
</style>
