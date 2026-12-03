<script lang="ts">
  import { fly } from "svelte/transition";
  import { app } from "../lib/app.svelte";
  import { api } from "../lib/bridge";
  import { avatar } from "../lib/pn";
  import Icon from "./Icon.svelte";

  let open = $state(false);
  const acc = $derived(app.account);

  function addAccount() {
    open = false;
    api.openPrism().catch((e) => app.error(e));
    app.toast("In Prism: Accounts → Manage Accounts → Add Microsoft. Come back here when you're done.", "info", {
      label: "Refresh",
      run: () => app.refreshAccounts(),
    });
  }
</script>

<svelte:window onclick={() => (open = false)} />

<div class="wrap">
  <button class="acc" class:open onclick={(e) => { e.stopPropagation(); open = !open; if (open) app.refreshAccounts(); }} aria-label="Minecraft account">
    {#if acc}
      <img class="pixel" src={avatar(acc.name, "head3d", 64)} alt="" width="30" height="30" />
      <div class="who">
        <div class="clamp-1">{acc.name}</div>
        <div class="dim">{app.accounts.length > 1 ? `${app.accounts.length} accounts` : "Minecraft account"}</div>
      </div>
    {:else}
      <div class="noacc"><Icon name="user" size={16} /></div>
      <div class="who"><div>Add account</div><div class="dim">Microsoft / Minecraft</div></div>
    {/if}
    <Icon name="up" size={15} />
  </button>

  {#if open}
    <div class="menu" transition:fly={{ y: 8, duration: 180 }} role="menu" tabindex="-1" onclick={(e) => e.stopPropagation()} onkeydown={() => {}}>
      <div class="label">Play as</div>
      {#each app.accounts as a (a.name)}
        <button class="item" class:on={acc?.name === a.name} onclick={() => { app.selectAccount(a.name); open = false; }}>
          <img class="pixel" src={avatar(a.name, "head3d", 48)} alt="" width="24" height="24" />
          <span class="clamp-1" style="flex:1">{a.name}</span>
          {#if acc?.name === a.name}<Icon name="check" size={15} />{/if}
        </button>
      {:else}
        <div class="dim" style="padding:6px 10px">No accounts yet.</div>
      {/each}
      <div class="sep"></div>
      <button class="item" onclick={() => { open = false; app.go("skins"); }}><Icon name="user" size={15} /> Skins & capes</button>
      <button class="item" onclick={addAccount}><Icon name="plus" size={15} /> Add Microsoft account</button>
    </div>
  {/if}
</div>

<style>
  .wrap { position: relative; margin-bottom: 8px; }
  .acc { width: 100%; display: flex; align-items: center; gap: 10px; padding: 8px 10px; border-radius: 12px; border: 1px solid var(--border); background: rgba(0, 0, 0, 0.18); color: var(--text-2); cursor: pointer; text-align: left; font: 600 13px var(--font); transition: background 0.2s, border-color 0.2s; }
  .acc:hover, .acc.open { background: var(--surface-2); border-color: var(--border-strong); }
  .acc img { border-radius: 7px; }
  .who { flex: 1; min-width: 0; color: var(--text); }
  .who .dim { font-size: 11px; font-weight: 500; }
  .noacc { width: 30px; height: 30px; border-radius: 8px; display: grid; place-items: center; background: var(--surface-2); }
  .menu { position: absolute; left: 0; right: 0; bottom: calc(100% + 8px); z-index: 40; padding: 6px; border-radius: 14px; background: rgba(22, 29, 54, 0.98); border: 1px solid var(--border-strong); box-shadow: var(--shadow); }
  .label { padding: 6px 10px 4px; font-size: 11px; font-weight: 700; text-transform: uppercase; letter-spacing: 0.08em; color: var(--text-3); }
  .item { display: flex; align-items: center; gap: 10px; width: 100%; height: 36px; padding: 0 10px; border: 0; border-radius: 9px; background: transparent; color: var(--text-2); font: 600 13px var(--font); cursor: pointer; text-align: left; }
  .item:hover { background: var(--surface-2); color: var(--text); }
  .item.on { color: var(--text); }
  .item img { border-radius: 5px; }
  .sep { height: 1px; background: var(--border); margin: 6px 4px; }
</style>
