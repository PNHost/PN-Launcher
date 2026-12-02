<script lang="ts">
  import { fly, fade } from "svelte/transition";
  import { app } from "../lib/app.svelte";
  import Icon from "./Icon.svelte";

  let busy = $state(false);
  async function login() {
    busy = true;
    await app.login();
    busy = false;
  }
  const features = [
    { icon: "instances", t: "Every Java version", d: "From Alpha to the newest snapshot, with Fabric, Quilt, Forge & NeoForge." },
    { icon: "browse", t: "Planet Nation content", d: "Modpacks, mods, shaders and resource packs installed in one click." },
    { icon: "servers", t: "Server List", d: "Find a server, and the right version is set up and joined for you." },
    { icon: "hosting", t: "Your game hosting", d: "Start, stop and chat with your hosted servers without opening the panel." },
  ];
</script>

<div class="welcome" in:fade={{ duration: 400 }} out:fade={{ duration: 300 }}>
  <div class="hero" in:fly={{ y: 30, duration: 700, delay: 100 }}>
    <div class="planet">
      <img src="/logo.png" alt="" width="112" height="112" />
      <div class="orbit"><span></span></div>
    </div>
    <h1>Welcome to <span class="grad-text">Planet Nation</span></h1>
    <p class="muted">Sign in with your Planet Nation account to start playing. One account for the launcher, the website and your game servers.</p>

    <button class="pn-login" onclick={login} disabled={busy}>
      {#if busy}<div class="spin"></div>Waiting for sign-in…{:else}<img src="/logo.png" alt="" width="22" height="22" /> Log in with Planet Nation{/if}
    </button>
    <p class="dim small">No account? You can create one on the sign-in page.<br />The launcher never sees your password and stores no API keys.</p>
  </div>

  <div class="features">
    {#each features as f, i}
      <div class="feat glass" in:fly={{ y: 24, duration: 600, delay: 300 + i * 90 }}>
        <div class="fi"><Icon name={f.icon} size={20} /></div>
        <div>
          <h3>{f.t}</h3>
          <p class="muted">{f.d}</p>
        </div>
      </div>
    {/each}
  </div>
</div>

<style>
  .welcome { position: relative; z-index: 2; height: 100%; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 46px; padding: 20px 40px 60px; text-align: center; }
  .hero { display: grid; justify-items: center; gap: 16px; max-width: 560px; }
  h1 { font-size: 40px; }
  .planet { position: relative; width: 170px; height: 170px; display: grid; place-items: center; margin-bottom: 6px; }
  .planet img { border-radius: 28px; box-shadow: 0 20px 60px rgba(91, 140, 255, 0.55); animation: bob 5s ease-in-out infinite; }
  @keyframes bob { 50% { transform: translateY(-8px) rotate(-4deg); } }
  .orbit { position: absolute; inset: 0; border-radius: 50%; border: 1px dashed rgba(255, 255, 255, 0.18); animation: orbit 14s linear infinite; }
  .orbit span { position: absolute; top: -5px; left: 50%; width: 10px; height: 10px; border-radius: 50%; background: var(--green); box-shadow: 0 0 16px var(--green); }
  @keyframes orbit { to { transform: rotate(360deg); } }
  .pn-login { display: inline-flex; align-items: center; gap: 12px; margin-top: 10px; height: 54px; padding: 0 30px; border-radius: 14px; border: 0; background: linear-gradient(135deg, #5b8cff, #8a5bff); color: #fff; font: 700 16px var(--font); cursor: pointer; box-shadow: 0 10px 34px rgba(91, 140, 255, 0.45); transition: transform 0.2s var(--ease), filter 0.2s, box-shadow 0.3s; position: relative; overflow: hidden; }
  .pn-login::after { content: ""; position: absolute; inset: 0; background: linear-gradient(110deg, transparent 30%, rgba(255, 255, 255, 0.35) 50%, transparent 70%); transform: translateX(-100%); animation: sheen 3.2s ease-in-out infinite; }
  @keyframes sheen { 60%, 100% { transform: translateX(100%); } }
  .pn-login:hover { filter: brightness(1.08); transform: translateY(-2px); box-shadow: 0 16px 44px rgba(91, 140, 255, 0.6); }
  .pn-login:disabled { cursor: progress; }
  .pn-login img { border-radius: 6px; }
  .small { font-size: 12px; line-height: 1.6; }
  .features { display: grid; grid-template-columns: repeat(4, minmax(0, 220px)); gap: 14px; text-align: left; }
  .feat { padding: 16px; display: grid; gap: 10px; }
  .feat p { font-size: 12.5px; line-height: 1.5; margin-top: 4px; }
  .fi { width: 38px; height: 38px; border-radius: 11px; display: grid; place-items: center; background: rgba(91, 140, 255, 0.16); color: #b9cbff; }
  @media (max-width: 1100px) { .features { grid-template-columns: repeat(2, minmax(0, 260px)); } }
</style>
