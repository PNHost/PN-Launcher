<script lang="ts">
  // Players on a server on this PC: who's online, the whitelist, operators and bans.
  import { onMount, onDestroy } from "svelte";
  import { app } from "../lib/app.svelte";
  import { api, on, type LocalServer, type PlayerAction, type ServerPlayers } from "../lib/bridge";
  import { avatar } from "../lib/pn";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";

  let { server }: { server: LocalServer } = $props();

  type Tab = "players" | "whitelist" | "ops" | "bans";
  let tab = $state<Tab>("players");
  let info = $state<ServerPlayers | null>(null);
  let filter = $state("");
  let busy = $state<string | null>(null);
  let addName = $state("");
  let addReason = $state("");
  let addIp = $state("");
  let ipReason = $state("");
  let banFor = $state<string | null>(null);
  let banReason = $state("");
  const unlisten: (() => void)[] = [];

  async function load() {
    try {
      info = await api.serverPlayers(server.id);
    } catch (e) {
      app.error(e);
    }
  }
  $effect(() => {
    void server.id;
    void server.state;
    load();
  });
  onMount(async () => {
    unlisten.push(await on<{ id: string; online: string[] }>("local-server-players", (m) => {
      if (m.id === server.id && info) info.online = m.online;
    }));
  });
  onDestroy(() => unlisten.forEach((u) => u()));

  const DONE: Record<PlayerAction, (t: string) => string> = {
    whitelist_add: (t) => `Added ${t} to the whitelist`,
    whitelist_remove: (t) => `Removed ${t} from the whitelist`,
    whitelist_on: () => "Whitelist turned on",
    whitelist_off: () => "Whitelist turned off",
    op: (t) => `Made ${t} an operator`,
    deop: (t) => `${t} is no longer an operator`,
    ban: (t) => `Banned ${t}`,
    pardon: (t) => `Unbanned ${t}`,
    ban_ip: (t) => `Banned ${t}`,
    pardon_ip: (t) => `Unbanned ${t}`,
    kick: (t) => `Kicked ${t}`,
  };

  async function act(action: PlayerAction, target = "", reason: string | null = null) {
    busy = `${action}:${target}`;
    try {
      const r = await api.serverPlayerAction(server.id, action, target, reason);
      // While running, the server's own reply is the most accurate message ("That player does not exist" …).
      app.toast(r.message ?? DONE[action](target), /not|unknown|no player|already|nothing changed|couldn't/i.test(r.message ?? "") ? "info" : "success");
      await load();
      return true;
    } catch (e) {
      app.error(e);
      return false;
    } finally {
      busy = null;
    }
  }

  async function add(action: PlayerAction) {
    const n = addName.trim();
    if (!n) return;
    if (await act(action, n, action === "ban" ? addReason.trim() || null : null)) { addName = ""; addReason = ""; }
  }
  async function banIp() {
    const ip = addIp.trim();
    if (!ip) return;
    if (await act("ban_ip", ip, ipReason.trim() || null)) { addIp = ""; ipReason = ""; }
  }
  async function confirmBan() {
    const n = banFor!;
    banFor = null;
    await act("ban", n, banReason.trim() || null);
    banReason = "";
  }

  const has = (list: { name: string }[] | undefined, n: string) => !!list?.some((p) => p.name.toLowerCase() === n.toLowerCase());
  const isOp = (n: string) => has(info?.ops, n);
  const isWl = (n: string) => has(info?.whitelist, n);
  const isBanned = (n: string) => has(info?.banned, n);
  const match = (n: string) => !filter.trim() || n.toLowerCase().includes(filter.trim().toLowerCase());
  const offline = $derived(info ? info.known.filter((p) => !info!.online.some((o) => o.toLowerCase() === p.name.toLowerCase())) : []);
  const working = (a: string, t = "") => busy === `${a}:${t}`;
  const when = (d: string) => { const t = Date.parse(d.replace(" ", "T").replace(" +", "+").replace(/(\d{2})(\d{2})$/, "$1:$2")); return isNaN(t) ? d : new Date(t).toLocaleDateString(); };
</script>

{#snippet head(name: string, size = 32)}
  <img class="head" src={avatar(name, "head3d", size * 2)} alt="" width={size} height={size} loading="lazy" onerror={(e) => ((e.currentTarget as HTMLImageElement).style.visibility = "hidden")} />
{/snippet}

{#snippet quick(name: string, online: boolean)}
  <div class="acts">
    {#if isOp(name)}
      <button class="btn ghost sm" disabled={!!busy} title="Take operator away" onclick={() => act("deop", name)}>{#if working("deop", name)}<div class="spin"></div>{:else}<Icon name="shield" size={13} />{/if} Deop</button>
    {:else}
      <button class="btn ghost sm" disabled={!!busy} title="Make operator" onclick={() => act("op", name)}>{#if working("op", name)}<div class="spin"></div>{:else}<Icon name="shield" size={13} />{/if} OP</button>
    {/if}
    {#if isWl(name)}
      <button class="btn ghost sm" disabled={!!busy} title="Remove from whitelist" onclick={() => act("whitelist_remove", name)}><Icon name="minus" size={13} /> Whitelist</button>
    {:else}
      <button class="btn ghost sm" disabled={!!busy} title="Add to whitelist" onclick={() => act("whitelist_add", name)}><Icon name="plus" size={13} /> Whitelist</button>
    {/if}
    {#if online}<button class="btn ghost sm" disabled={!!busy} title="Kick from the server" onclick={() => act("kick", name)}><Icon name="logout" size={13} /> Kick</button>{/if}
    {#if isBanned(name)}
      <button class="btn ghost sm" disabled={!!busy} onclick={() => act("pardon", name)}>Unban</button>
    {:else}
      <button class="btn ghost sm red" disabled={!!busy} onclick={() => { banReason = ""; banFor = name; }}>Ban</button>
    {/if}
  </div>
{/snippet}

{#if !info}
  <div class="skeleton" style="height:260px"></div>
{:else}
  <div class="row bar">
    <div class="seg">
      <button class:on={tab === "players"} onclick={() => (tab = "players")}><Icon name="users" size={14} /> Players <span class="n">{info.online.length}</span></button>
      <button class:on={tab === "whitelist"} onclick={() => (tab = "whitelist")}><Icon name="check" size={14} /> Whitelist <span class="n">{info.whitelist.length}</span></button>
      <button class:on={tab === "ops"} onclick={() => (tab = "ops")}><Icon name="shield" size={14} /> Operators <span class="n">{info.ops.length}</span></button>
      <button class:on={tab === "bans"} onclick={() => (tab = "bans")}><Icon name="x" size={14} /> Bans <span class="n">{info.banned.length + info.banned_ips.length}</span></button>
    </div>
    <span class="spacer"></span>
    <button class="btn ghost sm icon" aria-label="Refresh" onclick={load}><Icon name="refresh" size={14} /></button>
  </div>
  <p class="dim small note">
    {#if info.running}Changes are sent to the running server and apply right away.{:else}The server is offline. Changes are saved and apply when it starts.{/if}
    {#if !info.online_mode} Online mode is off, so players aren't checked against Microsoft accounts.{/if}
  </p>

  {#if tab === "players"}
    <input class="input sm" style="max-width:260px;margin-bottom:10px" placeholder="Search players" bind:value={filter} />
    <h4>Online now <span class="dim">{info.online.length} / {info.max_players}</span></h4>
    <div class="list">
      {#each info.online.filter(match) as n (n)}
        <div class="prow">
          {@render head(n)}
          <div class="who"><div class="row" style="gap:6px"><b class="clamp-1">{n}</b><span class="dot on"></span>{#if isOp(n)}<span class="chip accent">OP</span>{/if}{#if isWl(n)}<span class="chip">Whitelisted</span>{/if}</div></div>
          {@render quick(n, true)}
        </div>
      {:else}
        <div class="empty dim small">{info.running ? "Nobody is online." : "The server is offline."}</div>
      {/each}
    </div>
    <h4>Joined before</h4>
    <div class="list">
      {#each offline.filter((p) => match(p.name)) as p (p.uuid || p.name)}
        <div class="prow">
          {@render head(p.name)}
          <div class="who"><div class="row" style="gap:6px"><b class="clamp-1">{p.name}</b>{#if isOp(p.name)}<span class="chip accent">OP</span>{/if}{#if isWl(p.name)}<span class="chip">Whitelisted</span>{/if}{#if isBanned(p.name)}<span class="chip red">Banned</span>{/if}</div><div class="dim mono tiny clamp-1">{p.uuid}</div></div>
          {@render quick(p.name, false)}
        </div>
      {:else}
        <div class="empty dim small">Players show up here after they join once.</div>
      {/each}
    </div>

  {:else if tab === "whitelist"}
    <label class="toggle">
      <input type="checkbox" checked={info.whitelist_on} disabled={!!busy} onchange={(e) => act(e.currentTarget.checked ? "whitelist_on" : "whitelist_off")} />
      <span class="sw"></span>
      <span><span>Whitelist {info.whitelist_on ? "on" : "off"}</span><span class="dim small">{info.whitelist_on ? "Only the players below can join." : "Anyone can join. Turn it on to allow only the players below."}</span></span>
    </label>
    <form class="row add" onsubmit={(e) => { e.preventDefault(); add("whitelist_add"); }}>
      <input class="input sm" placeholder="Player name" maxlength="17" bind:value={addName} />
      <button class="btn primary sm" disabled={!addName.trim() || !!busy}>{#if working("whitelist_add", addName.trim())}<div class="spin"></div>{:else}<Icon name="plus" size={14} />{/if} Add</button>
    </form>
    <div class="list">
      {#each info.whitelist as p (p.uuid || p.name)}
        <div class="prow">
          {@render head(p.name)}
          <div class="who"><b class="clamp-1">{p.name}</b><div class="dim mono tiny clamp-1">{p.uuid}</div></div>
          <button class="btn ghost sm" disabled={!!busy} onclick={() => act("whitelist_remove", p.name)}><Icon name="trash" size={13} /> Remove</button>
        </div>
      {:else}
        <div class="empty dim small">Nobody is on the whitelist yet.</div>
      {/each}
    </div>

  {:else if tab === "ops"}
    <p class="dim small" style="margin:0 0 10px">Operators can use admin commands like /gamemode, /tp and /ban.</p>
    <form class="row add" onsubmit={(e) => { e.preventDefault(); add("op"); }}>
      <input class="input sm" placeholder="Player name" maxlength="17" bind:value={addName} />
      <button class="btn primary sm" disabled={!addName.trim() || !!busy}>{#if working("op", addName.trim())}<div class="spin"></div>{:else}<Icon name="shield" size={14} />{/if} Make operator</button>
    </form>
    <div class="list">
      {#each info.ops as p (p.uuid || p.name)}
        <div class="prow">
          {@render head(p.name)}
          <div class="who"><div class="row" style="gap:6px"><b class="clamp-1">{p.name}</b><span class="chip accent" title="Permission level">Level {p.level}</span></div><div class="dim mono tiny clamp-1">{p.uuid}</div></div>
          <button class="btn ghost sm" disabled={!!busy} onclick={() => act("deop", p.name)}><Icon name="minus" size={13} /> Deop</button>
        </div>
      {:else}
        <div class="empty dim small">No operators yet.</div>
      {/each}
    </div>

  {:else}
    <h4>Banned players</h4>
    <form class="row add" onsubmit={(e) => { e.preventDefault(); add("ban"); }}>
      <input class="input sm" placeholder="Player name" maxlength="17" bind:value={addName} />
      <input class="input sm grow" placeholder="Reason (optional)" maxlength="200" bind:value={addReason} />
      <button class="btn danger sm" disabled={!addName.trim() || !!busy}>Ban</button>
    </form>
    <div class="list">
      {#each info.banned as b (b.uuid || b.name)}
        <div class="prow">
          {@render head(b.name)}
          <div class="who"><b class="clamp-1">{b.name}</b><div class="dim tiny clamp-1">{b.reason || "No reason"} · {when(b.created)}{b.expires && b.expires !== "forever" ? ` · until ${when(b.expires)}` : ""}{b.source ? ` · by ${b.source}` : ""}</div></div>
          <button class="btn ghost sm" disabled={!!busy} onclick={() => act("pardon", b.name)}>Unban</button>
        </div>
      {:else}
        <div class="empty dim small">No banned players.</div>
      {/each}
    </div>
    <h4>Banned IP addresses</h4>
    <form class="row add" onsubmit={(e) => { e.preventDefault(); banIp(); }}>
      <input class="input sm mono" placeholder="IP address" maxlength="45" bind:value={addIp} />
      <input class="input sm grow" placeholder="Reason (optional)" maxlength="200" bind:value={ipReason} />
      <button class="btn danger sm" disabled={!addIp.trim() || !!busy}>Ban IP</button>
    </form>
    <div class="list">
      {#each info.banned_ips as b (b.name)}
        <div class="prow">
          <div class="ipic"><Icon name="globe" size={15} /></div>
          <div class="who"><b class="mono clamp-1">{b.name}</b><div class="dim tiny clamp-1">{b.reason || "No reason"} · {when(b.created)}</div></div>
          <button class="btn ghost sm" disabled={!!busy} onclick={() => act("pardon_ip", b.name)}>Unban</button>
        </div>
      {:else}
        <div class="empty dim small">No banned IP addresses.</div>
      {/each}
    </div>
  {/if}
{/if}

{#if banFor}
  {@const n = banFor}
  <Modal title="Ban {n}?" width={420} onclose={() => (banFor = null)}>
    <p class="muted" style="margin-top:0">{n} can't join until unbanned{info?.online.includes(n) ? ", and is kicked now" : ""}.</p>
    <input class="input" placeholder="Reason (optional, shown to the player)" maxlength="200" bind:value={banReason} onkeydown={(e) => e.key === "Enter" && confirmBan()} />
    {#snippet footer()}
      <button class="btn ghost" onclick={() => (banFor = null)}>Cancel</button>
      <button class="btn danger" onclick={confirmBan}>Ban</button>
    {/snippet}
  </Modal>
{/if}

<style>
  .small { font-size: 12px; }
  .tiny { font-size: 11px; }
  .bar { gap: 8px; flex-wrap: wrap; margin-bottom: 8px; }
  .n { margin-left: 4px; padding: 0 6px; border-radius: 8px; font-size: 11px; background: rgba(255, 255, 255, 0.1); }
  .note { margin: 0 0 12px; }
  h4 { margin: 14px 0 8px; font-size: 12px; letter-spacing: 0.06em; text-transform: uppercase; color: var(--text-2); }
  h4:first-of-type { margin-top: 4px; }
  .list { display: grid; grid-template-columns: minmax(0, 1fr); gap: 4px; max-height: 340px; overflow-y: auto; }
  .prow { display: flex; align-items: center; gap: 10px; padding: 6px 8px 6px 10px; min-height: 48px; border-radius: 9px; background: var(--surface); border: 1px solid transparent; }
  .prow:hover { border-color: var(--border); }
  .head { width: 32px; height: 32px; flex: none; image-rendering: pixelated; }
  .ipic { width: 32px; height: 32px; flex: none; display: grid; place-items: center; border-radius: 8px; background: rgba(255, 255, 255, 0.05); color: var(--text-3); }
  .who { flex: 1; min-width: 0; display: grid; gap: 2px; }
  .acts { display: flex; gap: 4px; flex-wrap: wrap; justify-content: flex-end; }
  .acts .red { color: #ff8fa3; }
  .chip { height: 18px; font-size: 10.5px; padding: 0 6px; }
  .empty { padding: 14px; border-radius: 9px; border: 1px dashed var(--border); text-align: center; }
  .add { gap: 6px; margin-bottom: 10px; flex-wrap: wrap; }
  .add .input { width: 180px; }
  .add .grow { flex: 1; min-width: 160px; }
  .toggle { display: flex; gap: 12px; align-items: flex-start; margin-bottom: 12px; padding: 12px; border-radius: 12px; background: var(--surface); border: 1px solid var(--border); cursor: pointer; }
  .toggle > span:last-child { display: grid; gap: 3px; }
  .toggle input { position: absolute; opacity: 0; width: 0; height: 0; }
  .sw { position: relative; width: 36px; height: 21px; flex: none; margin-top: 1px; border-radius: 21px; background: rgba(255, 255, 255, 0.12); transition: background 0.2s; }
  .sw::after { content: ""; position: absolute; top: 3px; left: 3px; width: 15px; height: 15px; border-radius: 50%; background: white; transition: transform 0.2s var(--ease); }
  .toggle input:checked + .sw { background: var(--accent); }
  .toggle input:checked + .sw::after { transform: translateX(15px); }
  .toggle input:focus-visible + .sw { outline: 2px solid var(--accent); outline-offset: 2px; }
</style>
