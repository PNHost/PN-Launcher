<script lang="ts">
  import { fly, fade } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import { app } from "./lib/app.svelte";
  import Background from "./components/Background.svelte";
  import TitleBar from "./components/TitleBar.svelte";
  import Sidebar from "./components/Sidebar.svelte";
  import Toasts from "./components/Toasts.svelte";
  import Welcome from "./components/Welcome.svelte";
  import Home from "./pages/Home.svelte";
  import Instances from "./pages/Instances.svelte";
  import Browse from "./pages/Browse.svelte";
  import Servers from "./pages/Servers.svelte";
  import Hosting from "./pages/Hosting.svelte";
  import Settings from "./pages/Settings.svelte";
  import Skins from "./pages/Skins.svelte";
  import Modal from "./components/Modal.svelte";
  import MsaLogin from "./components/MsaLogin.svelte";

  app.boot();

  const pages = { home: Home, instances: Instances, browse: Browse, servers: Servers, hosting: Hosting, skins: Skins, settings: Settings };
  const Current = $derived(pages[app.page]);
</script>

<Background />
<div class="shell">
  <TitleBar />
  {#if app.booting}
    <div class="boot" out:fade={{ duration: 250 }}>
      <img src="/logo.png" alt="" width="72" height="72" />
      <div class="spin"></div>
    </div>
  {:else if !app.user}
    <Welcome />
  {:else}
    <div class="main" in:fade={{ duration: 400 }}>
      <Sidebar />
      <main class="content">
        {#key app.page}
          <div class="pagewrap" in:fly={{ y: 18, duration: 420, easing: cubicOut, delay: 90 }} out:fade={{ duration: 90 }}>
            <Current />
          </div>
        {/key}
      </main>
    </div>
  {/if}
</div>
<Toasts />

{#if app.showMsa}<MsaLogin onclose={() => (app.showMsa = false)} />{/if}

{#if app.confirm}
  {@const c = app.confirm}
  <Modal title={c.title} width={440} onclose={() => (app.confirm = null)}>
    <p class="muted" style="line-height:1.6">{c.text}</p>
    {#snippet footer()}
      <button class="btn ghost" onclick={() => (app.confirm = null)}>Cancel</button>
      {#if c.alt}<button class="btn primary" onclick={() => { const run = c.alt!.run; app.confirm = null; run(); }}>{c.alt.label}</button>{/if}
      <button class="btn {c.danger ? 'danger' : 'primary'}" onclick={() => { const run = c.run; app.confirm = null; run(); }}>{c.ok}</button>
    {/snippet}
  </Modal>
{/if}

<style>
  .shell { position: relative; z-index: 1; height: 100%; display: flex; flex-direction: column; }
  .main { flex: 1; display: flex; min-height: 0; }
  .content { flex: 1; min-width: 0; position: relative; margin: 0 10px 10px 0; border-radius: 22px; background: rgba(10, 14, 28, 0.55); border: 1px solid var(--border); backdrop-filter: blur(24px); overflow: hidden; display: grid; }
  .pagewrap { grid-area: 1 / 1; min-height: 0; height: 100%; }
  .boot { flex: 1; display: grid; place-items: center; align-content: center; gap: 22px; }
  .boot img { border-radius: 20px; animation: pulse 1.6s ease-in-out infinite; }
  @keyframes pulse { 50% { transform: scale(1.06); filter: drop-shadow(0 0 24px rgba(91, 140, 255, 0.6)); } }
</style>
