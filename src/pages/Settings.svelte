<script lang="ts">
  import { onMount } from "svelte";
  import { fly } from "svelte/transition";
  import { app } from "../lib/app.svelte";
  import { api, openUrl, inTauri, type McAccount, type PrismInfo, type PanelStatus } from "../lib/bridge";
  import { avatar, PN } from "../lib/pn";
  import Icon from "../components/Icon.svelte";

  let prism = $state<PrismInfo | null>(null);
  let accounts = $state<McAccount[] | null>(null);
  let panel = $state<PanelStatus | null>(null);

  async function load() {
    api.prismInfo().then((p) => (prism = p)).catch((e) => app.error(e));
    api.mcAccounts().then((a) => (accounts = a)).catch(() => (accounts = []));
    api.panelStatus().then((p) => (panel = p)).catch(() => {});
  }
  onMount(load);

  async function disconnectPanel() {
    await api.panelDisconnect().catch((e) => app.error(e));
    panel = await api.panelStatus();
  }
</script>

<div class="page">
  <div class="page-head"><div><h1>Settings</h1><p class="muted">Your accounts, the game engine and privacy.</p></div></div>

  <div class="cards">
    <section class="glass box" in:fly={{ y: 16, duration: 400 }}>
      <div class="bh"><Icon name="user" size={18} /><h2>Planet Nation account</h2></div>
      <div class="row" style="gap:14px">
        <div class="av">{(app.user?.preferred_username ?? "?")[0].toUpperCase()}</div>
        <div style="flex:1;min-width:0">
          <h3>{app.user?.preferred_username}</h3>
          <div class="muted small">{app.user?.email ?? "No email on file"}
            {#if app.user?.email}{#if app.user.email_verified}<span class="chip green" style="margin-left:6px">Verified</span>{:else}<span class="chip amber" style="margin-left:6px">Unverified</span>{/if}{/if}
          </div>
          <div class="dim small">Account ID {app.user?.sub}</div>
        </div>
      </div>
      <div class="row" style="margin-top:16px;flex-wrap:wrap">
        <button class="btn sm" onclick={() => openUrl(`${PN}/account/`)}><Icon name="external" size={14} /> Manage account</button>
        <button class="btn sm" onclick={() => openUrl(`${PN}/account/apps/`)}><Icon name="shield" size={14} /> Connected apps</button>
        <span class="spacer"></span>
        <button class="btn danger sm" onclick={() => app.logout()}><Icon name="logout" size={14} /> Sign out</button>
      </div>
    </section>

    <section class="glass box" in:fly={{ y: 16, duration: 400, delay: 60 }}>
      <div class="bh"><Icon name="key" size={18} /><h2>Minecraft accounts</h2></div>
      <p class="muted small">Microsoft sign-in is handled by Prism Launcher. Its tokens never leave Prism's own files.</p>
      <div class="col" style="margin:12px 0;gap:8px">
        {#if accounts === null}
          <div class="skeleton" style="height:52px"></div>
        {:else}
          {#each accounts as a (a.name)}
            <div class="acc">
              <img src={avatar(a.name, "head3d", 64)} alt="" width="36" height="36" />
              <div style="flex:1"><b>{a.name}</b><div class="dim small">{a.type}</div></div>
              {#if a.active}<span class="chip green">Active</span>{/if}
            </div>
          {:else}
            <div class="dim">No Minecraft account added yet.</div>
          {/each}
        {/if}
      </div>
      <div class="row">
        <button class="btn primary sm" onclick={() => api.openPrism().catch((e) => app.error(e))}><Icon name="plus" size={14} /> Add / manage accounts</button>
        <button class="btn ghost sm" onclick={load}><Icon name="refresh" size={14} /> Refresh</button>
      </div>
      <p class="dim small" style="margin-top:10px">In the Prism window, open <b>Accounts → Manage Accounts → Add Microsoft</b>.</p>
    </section>

    <section class="glass box" in:fly={{ y: 16, duration: 400, delay: 120 }}>
      <div class="bh"><Icon name="instances" size={18} /><h2>Game engine</h2></div>
      {#if prism}
        {#if prism.found}
          <div class="row"><span class="dot on"></span><b>Prism Launcher</b><span class="chip">{prism.kind}</span></div>
          <div class="dim small mono path">{prism.path}</div>
        {:else}
          <div class="row"><span class="dot off"></span><b>Prism Launcher not found</b></div>
          <p class="muted small" style="margin-top:6px">Install Prism Launcher, or use a PN Launcher build that bundles it.</p>
          <button class="btn sm" style="margin-top:10px" onclick={() => openUrl("https://prismlauncher.org/download/")}><Icon name="download" size={14} /> Get Prism Launcher</button>
        {/if}
        <div class="dim small" style="margin-top:12px">Data folder</div>
        <div class="mono small path">{prism.data_dir}</div>
        <button class="btn sm" style="margin-top:12px" disabled={!prism.found} onclick={() => api.openPrism().catch((e) => app.error(e))}><Icon name="settings" size={14} /> Open Prism (Java, memory, advanced)</button>
      {:else}
        <div class="skeleton" style="height:90px"></div>
      {/if}
    </section>

    <section class="glass box" in:fly={{ y: 16, duration: 400, delay: 180 }}>
      <div class="bh"><Icon name="shield" size={18} /><h2>Privacy & security</h2></div>
      <ul class="sec">
        <li><Icon name="check" size={14} /> Planet Nation sign-in uses OAuth with PKCE — no client secret and no password ever reaches the launcher.</li>
        <li><Icon name="check" size={14} /> Only your Planet Nation refresh token is saved, in your system keychain.</li>
        <li><Icon name="check" size={14} /> The game panel is reached through Planet Nation SSO. Its session is in memory only.</li>
        <li><Icon name="check" size={14} /> Sign-in windows can't talk to the launcher; links open in your browser.</li>
      </ul>
      <div class="row" style="margin-top:12px">
        <span class="dot" class:on={panel?.connected}></span>
        <span class="small">Game panel {panel?.connected ? "connected" : "not connected"}</span>
        <span class="spacer"></span>
        {#if panel?.connected}<button class="btn sm" onclick={disconnectPanel}>Disconnect panel</button>{/if}
      </div>
    </section>
  </div>

  <p class="dim small about">PN Launcher 0.1.0 · Powered by <a href="https://prismlauncher.org" data-external>Prism Launcher</a> · {inTauri ? "Desktop" : "Browser preview"} · Not affiliated with Mojang or Microsoft.</p>
</div>

<style>
  .cards { display: grid; grid-template-columns: repeat(auto-fill, minmax(420px, 1fr)); gap: 16px; }
  .box { padding: 20px; }
  .bh { display: flex; align-items: center; gap: 10px; margin-bottom: 14px; color: #b9cbff; }
  .bh h2 { color: var(--text); font-size: 17px; }
  .small { font-size: 12.5px; }
  .av { width: 54px; height: 54px; border-radius: 16px; background: var(--grad); display: grid; place-items: center; font-size: 24px; font-weight: 800; flex: none; box-shadow: 0 8px 24px rgba(91, 140, 255, 0.4); }
  .acc { display: flex; align-items: center; gap: 12px; padding: 8px 12px; border-radius: 12px; background: var(--surface); border: 1px solid var(--border); }
  .acc img { border-radius: 8px; image-rendering: pixelated; }
  .path { word-break: break-all; color: var(--text-2); margin-top: 4px; user-select: text; }
  .sec { list-style: none; padding: 0; margin: 0; display: grid; gap: 10px; }
  .sec li { display: flex; gap: 10px; align-items: flex-start; color: var(--text-2); font-size: 13px; line-height: 1.5; }
  .sec li :global(svg) { color: var(--green); margin-top: 3px; }
  .about { margin-top: 26px; text-align: center; }
</style>
