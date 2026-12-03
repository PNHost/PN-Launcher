<script lang="ts">
  import { onMount } from "svelte";
  import { fly } from "svelte/transition";
  import { app } from "../lib/app.svelte";
  import { api, openUrl, inTauri, type PrismInfo, type PanelStatus, type GlobalSettings } from "../lib/bridge";
  import { avatar, PN } from "../lib/pn";
  import Icon from "../components/Icon.svelte";
  import UserAvatar from "../components/UserAvatar.svelte";

  let prism = $state<PrismInfo | null>(null);
  let panel = $state<PanelStatus | null>(null);
  let g = $state<GlobalSettings | null>(null);
  let saving = $state(false);
  let busyAcc = $state<string | null>(null);

  async function load() {
    api.prismInfo().then((p) => (prism = p)).catch((e) => app.error(e));
    app.refreshAccounts();
    api.panelStatus().then((p) => (panel = p)).catch(() => {});
    api.globalSettings().then((x) => (g = x)).catch(() => {});
  }

  async function accAction(uuid: string, what: "default" | "refresh" | "remove" | "remove-now", name: string) {
    if (what === "remove") {
      app.confirm = {
        title: `Remove ${name}?`,
        text: "This signs the account out of the launcher. You can add it again any time.",
        ok: "Remove",
        danger: true,
        run: () => accAction(uuid, "remove-now", name),
      };
      return;
    }
    busyAcc = uuid;
    try {
      if (what === "default") await api.msaSetDefault(uuid);
      else if (what === "refresh") { await api.msaRefresh(uuid); app.toast(`Signed in again as ${name}`, "success"); }
      else { await api.msaRemove(uuid); app.toast(`Removed ${name}`, "success"); }
      await app.refreshAccounts();
    } catch (e) {
      app.error(e);
    } finally {
      busyAcc = null;
    }
  }

  async function saveGlobal() {
    if (!g) return;
    saving = true;
    try {
      await api.saveGlobalSettings(g);
      app.toast("Game defaults saved", "success");
    } catch (e) {
      app.error(e);
    } finally {
      saving = false;
    }
  }
  const gb = (mb: number) => (mb / 1024).toFixed(mb % 1024 ? 1 : 0);
  onMount(load);

  async function disconnectPanel() {
    await api.panelDisconnect().catch((e) => app.error(e));
    panel = await api.panelStatus();
  }
</script>

<div class="page">
  <div class="page-head"><div><h1>Settings</h1><p class="muted">Your accounts, game defaults and privacy.</p></div></div>

  <div class="cards">
    <section class="glass box" in:fly={{ y: 16, duration: 400 }}>
      <div class="bh"><Icon name="user" size={18} /><h2>Planet Nation account</h2></div>
      <div class="row" style="gap:14px">
        <div class="av"><UserAvatar size={54} radius={16} /></div>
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
      <p class="muted small">Sign in with Microsoft right here. You can add several accounts and pick who plays from the sidebar.</p>
      <div class="col" style="margin:12px 0;gap:8px">
        {#each app.accounts as a (a.uuid ?? a.name)}
          <div class="acc">
            <img src={avatar(a.name, "head3d", 64)} alt="" width="36" height="36" />
            <div style="flex:1;min-width:0">
              <b>{a.name}</b>
              <div class="dim small">{a.session_valid ? "Signed in" : "Session expired — renews automatically"}</div>
            </div>
            {#if a.active}<span class="chip green">Default</span>{/if}
            {#if busyAcc === a.uuid}<div class="spin"></div>{:else}
              {#if !a.active}<button class="btn ghost sm" onclick={() => accAction(a.uuid!, "default", a.name)}>Make default</button>{/if}
              <button class="btn ghost sm icon" title="Sign in again" aria-label="Sign in again as {a.name}" onclick={() => accAction(a.uuid!, "refresh", a.name)}><Icon name="refresh" size={14} /></button>
              <button class="btn ghost sm icon" title="Remove" aria-label="Remove {a.name}" onclick={() => accAction(a.uuid!, "remove", a.name)}><Icon name="trash" size={14} /></button>
            {/if}
          </div>
        {:else}
          <div class="dim">No Minecraft account added yet.</div>
        {/each}
      </div>
      <button class="btn primary sm" onclick={() => app.addAccount()}><Icon name="plus" size={14} /> Add Microsoft account</button>
    </section>

    <section class="glass box" in:fly={{ y: 16, duration: 400, delay: 120 }}>
      <div class="bh"><Icon name="instances" size={18} /><h2>Game defaults</h2></div>
      {#if g}
        <div class="row"><b>Memory</b><span class="spacer"></span><span class="chip accent">{gb(g.max_mem)} GB</span></div>
        <input type="range" min="1024" max={Math.max(2048, Math.min(g.system_mem - 1024, 32768))} step="256" bind:value={g.max_mem} aria-label="Default maximum memory" style="width:100%;accent-color:var(--accent);margin:8px 0" />
        <p class="dim small">Used by instances without their own memory setting. Your computer has {gb(g.system_mem)} GB.</p>
        <div class="row" style="gap:10px;margin-top:12px">
          <label class="field" style="flex:1">Window width<input class="input" type="number" bind:value={g.width} /></label>
          <label class="field" style="flex:1">Height<input class="input" type="number" bind:value={g.height} /></label>
        </div>
        <label class="field" style="margin-top:10px">Java arguments<input class="input mono" placeholder="-XX:+UseG1GC" bind:value={g.jvm_args} /></label>
        <div class="row" style="margin-top:12px">
          <span class="dim small">{prism?.found ? `Engine: Prism Launcher (${prism.kind})` : "Engine not found"}</span>
          <span class="spacer"></span>
          <button class="btn primary sm" disabled={saving} onclick={saveGlobal}>{#if saving}<div class="spin" style="width:13px;height:13px"></div>{/if} Save</button>
        </div>
      {:else}
        <div class="skeleton" style="height:180px"></div>
      {/if}
    </section>

    <section class="glass box" in:fly={{ y: 16, duration: 400, delay: 180 }}>
      <div class="bh"><Icon name="shield" size={18} /><h2>Privacy & security</h2></div>
      <ul class="sec">
        <li><Icon name="check" size={14} /> Planet Nation sign-in uses OAuth with PKCE — no client secret and no password ever reaches the launcher.</li>
        <li><Icon name="check" size={14} /> Only your Planet Nation refresh token is saved, in your system keychain.</li>
        <li><Icon name="check" size={14} /> The game panel is reached through Planet Nation SSO. Its session is in memory only.</li>
        <li><Icon name="check" size={14} /> Microsoft passwords are typed only on microsoft.com; Minecraft sessions stay in the game engine's account file.</li>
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
  .av { border-radius: 16px; flex: none; box-shadow: 0 8px 24px rgba(91, 140, 255, 0.4); }
  .acc { display: flex; align-items: center; gap: 12px; padding: 8px 12px; border-radius: 12px; background: var(--surface); border: 1px solid var(--border); }
  .acc img { border-radius: 8px; image-rendering: pixelated; }
  .sec { list-style: none; padding: 0; margin: 0; display: grid; gap: 10px; }
  .sec li { display: flex; gap: 10px; align-items: flex-start; color: var(--text-2); font-size: 13px; line-height: 1.5; }
  .sec li :global(svg) { color: var(--green); margin-top: 3px; }
  .about { margin-top: 26px; text-align: center; }
</style>
