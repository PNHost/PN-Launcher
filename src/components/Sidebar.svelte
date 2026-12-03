<script lang="ts">
  import { app, type Page } from "../lib/app.svelte";
  import Icon from "./Icon.svelte";
  import AccountSwitcher from "./AccountSwitcher.svelte";

  const items: { id: Page; label: string; icon: string }[] = [
    { id: "home", label: "Home", icon: "home" },
    { id: "instances", label: "Instances", icon: "instances" },
    { id: "browse", label: "Browse", icon: "browse" },
    { id: "servers", label: "Servers", icon: "servers" },
    { id: "hosting", label: "Hosting", icon: "hosting" },
    { id: "skins", label: "Skins", icon: "user" },
  ];
  const idx = $derived(items.findIndex((i) => i.id === app.page));
  const name = $derived(app.user?.preferred_username ?? "Explorer");
</script>

<nav class="sidebar">
  <div class="logo">
    <img src="/logo.png" alt="" width="40" height="40" />
    <div>
      <div class="t1">Planet Nation</div>
      <div class="t2">Launcher</div>
    </div>
  </div>

  <div class="items">
    {#if idx >= 0}
      <div class="indicator" style="transform: translateY({idx * 48}px)"></div>
    {/if}
    {#each items as it}
      <button class="item" class:on={app.page === it.id} onclick={() => app.go(it.id)}>
        <Icon name={it.icon} size={19} />
        <span>{it.label}</span>
      </button>
    {/each}
  </div>

  <div class="spacer"></div>

  <AccountSwitcher />
  <button class="me" class:on={app.page === "settings"} onclick={() => app.go("settings")}>
    <div class="avatar">{name.slice(0, 1).toUpperCase()}</div>
    <div class="who">
      <div class="clamp-1">{name}</div>
      <div class="dim">Planet Nation account</div>
    </div>
    <Icon name="settings" size={17} />
  </button>
</nav>

<style>
  .sidebar { width: 232px; flex: none; display: flex; flex-direction: column; padding: 6px 14px 16px; position: relative; z-index: 2; }
  .logo { display: flex; align-items: center; gap: 12px; padding: 6px 8px 22px; }
  .logo img { border-radius: 12px; box-shadow: 0 6px 24px rgba(91, 140, 255, 0.45); animation: float 6s ease-in-out infinite; }
  @keyframes float { 50% { transform: translateY(-3px) rotate(-3deg); } }
  .t1 { font-weight: 800; font-size: 15px; letter-spacing: -0.01em; }
  .t2 { font-size: 11px; color: var(--text-3); font-weight: 600; text-transform: uppercase; letter-spacing: 0.14em; }
  .items { position: relative; display: flex; flex-direction: column; gap: 4px; }
  .indicator { position: absolute; left: 0; right: 0; top: 0; height: 44px; border-radius: 12px; background: linear-gradient(135deg, rgba(91, 140, 255, 0.22), rgba(138, 91, 255, 0.16)); border: 1px solid rgba(91, 140, 255, 0.3); box-shadow: 0 6px 24px rgba(91, 140, 255, 0.18); transition: transform 0.45s var(--ease); }
  .indicator::before { content: ""; position: absolute; left: -14px; top: 12px; bottom: 12px; width: 3px; border-radius: 3px; background: var(--grad); }
  .item { position: relative; z-index: 1; display: flex; align-items: center; gap: 12px; height: 44px; padding: 0 14px; border: 0; border-radius: 12px; background: transparent; color: var(--text-2); font: 600 14px var(--font); cursor: pointer; text-align: left; transition: color 0.2s, background 0.2s; }
  .item:hover { color: var(--text); background: rgba(255, 255, 255, 0.04); }
  .item.on { color: white; background: transparent; }
  .item :global(svg) { transition: transform 0.3s var(--ease); }
  .item:hover :global(svg) { transform: scale(1.12); }
  .spacer { flex: 1; }
  .me { display: flex; align-items: center; gap: 10px; padding: 10px; border-radius: 14px; border: 1px solid var(--border); background: var(--surface); color: var(--text-2); cursor: pointer; text-align: left; font: 600 13px var(--font); transition: background 0.2s, border-color 0.2s; }
  .me:hover, .me.on { background: var(--surface-2); border-color: var(--border-strong); color: var(--text); }
  .me .who { flex: 1; min-width: 0; color: var(--text); }
  .me .who .dim { font-size: 11px; font-weight: 500; }
  .avatar { width: 34px; height: 34px; border-radius: 10px; background: var(--grad); display: grid; place-items: center; font-weight: 800; color: white; flex: none; }
</style>
