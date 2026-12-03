<script lang="ts">
  // Add a Microsoft / Minecraft account without leaving the launcher (device-code sign-in).
  import { onMount, onDestroy } from "svelte";
  import { fly } from "svelte/transition";
  import { app } from "../lib/app.svelte";
  import { api, on, openUrl } from "../lib/bridge";
  import Modal from "./Modal.svelte";
  import Icon from "./Icon.svelte";

  let { onclose }: { onclose: () => void } = $props();

  let code = $state<{ user_code: string; verification_uri: string; expires_in: number } | null>(null);
  let stage = $state<"starting" | "waiting" | "xbox" | "minecraft" | "profile" | "done" | "error">("starting");
  let message = $state("");
  let copied = $state(false);
  let unlisten: (() => void) | undefined;

  const STEPS = [
    { id: "waiting", label: "Sign in with Microsoft" },
    { id: "xbox", label: "Xbox Live" },
    { id: "minecraft", label: "Minecraft" },
    { id: "profile", label: "Your profile" },
  ];
  const stepIndex = $derived(STEPS.findIndex((s) => s.id === stage));

  async function start() {
    stage = "starting";
    message = "";
    try {
      code = await api.msaStart();
      stage = "waiting";
      copy();
      openUrl(code.verification_uri);
    } catch (e) {
      stage = "error";
      message = String((e as any)?.message ?? e);
    }
  }

  async function copy() {
    if (!code) return;
    await navigator.clipboard.writeText(code.user_code).catch(() => {});
    copied = true;
    setTimeout(() => (copied = false), 2000);
  }

  onMount(async () => {
    unlisten = await on<{ stage: string; message: string }>("msa-progress", (p) => {
      stage = p.stage as any;
      message = p.message;
      if (p.stage === "done") {
        app.toast(`Added ${p.message}`, "success");
        app.refreshAccounts().then(() => app.selectAccount(p.message));
        setTimeout(onclose, 900);
      }
    });
    start();
  });
  onDestroy(() => {
    unlisten?.();
    if (stage !== "done") api.msaCancel().catch(() => {});
  });
</script>

<Modal title="Add a Microsoft account" width={480} {onclose}>
  {#if stage === "error"}
    <div class="center" in:fly={{ y: 8, duration: 250 }}>
      <div class="big err"><Icon name="x" size={28} /></div>
      <p class="muted">{message}</p>
      <button class="btn primary" onclick={start}><Icon name="refresh" size={15} /> Try again</button>
    </div>
  {:else if stage === "done"}
    <div class="center" in:fly={{ y: 8, duration: 250 }}>
      <div class="big ok"><Icon name="check" size={30} /></div>
      <h3>Signed in as {message}</h3>
    </div>
  {:else}
    <p class="muted">A Microsoft page opened in your browser. Enter this code there and sign in with the account that owns Minecraft:</p>
    <button class="code" onclick={copy} title="Copy code" disabled={!code}>
      {#if code}{code.user_code}{:else}<div class="spin"></div>{/if}
      <span class="copy">{copied ? "Copied!" : "Click to copy"}</span>
    </button>
    {#if code}
      <button class="btn sm" style="margin:0 auto;display:flex" onclick={() => openUrl(code!.verification_uri)}><Icon name="external" size={13} /> {code.verification_uri.replace("https://", "")}</button>
    {/if}
    <div class="steps">
      {#each STEPS as s, i}
        <div class="step" class:on={i === stepIndex} class:past={i < stepIndex}>
          <span class="b">{#if i < stepIndex}<Icon name="check" size={12} />{:else if i === stepIndex}<span class="spin small"></span>{:else}{i + 1}{/if}</span>
          {s.label}
        </div>
      {/each}
    </div>
    <p class="dim small">Your password goes only to Microsoft. The launcher keeps the sign-in in the same place as Prism Launcher, so the game can use it.</p>
  {/if}
</Modal>

<style>
  .center { display: grid; justify-items: center; gap: 12px; text-align: center; padding: 10px 0; }
  .big { width: 60px; height: 60px; border-radius: 18px; display: grid; place-items: center; }
  .big.ok { background: rgba(61, 220, 151, 0.18); color: var(--green); }
  .big.err { background: rgba(255, 91, 122, 0.18); color: var(--red); }
  .code { position: relative; display: grid; place-items: center; width: 100%; margin: 16px 0 10px; padding: 18px 0 26px; border-radius: 16px; border: 1px dashed rgba(91, 140, 255, 0.5); background: rgba(91, 140, 255, 0.08); color: white; font: 800 34px var(--mono); letter-spacing: 0.2em; cursor: pointer; transition: background 0.2s; }
  .code:hover { background: rgba(91, 140, 255, 0.14); }
  .copy { position: absolute; bottom: 8px; font: 600 11px var(--font); letter-spacing: 0.04em; color: var(--text-3); }
  .steps { display: grid; gap: 8px; margin: 18px 0 14px; }
  .step { display: flex; align-items: center; gap: 10px; color: var(--text-3); font-weight: 600; font-size: 13px; }
  .step.on { color: var(--text); }
  .step.past { color: var(--green); }
  .b { width: 24px; height: 24px; border-radius: 50%; display: grid; place-items: center; background: var(--surface-2); font-size: 11px; }
  .step.past .b { background: rgba(61, 220, 151, 0.2); }
  .spin.small { width: 12px; height: 12px; border-width: 2px; }
  .small { font-size: 12px; line-height: 1.5; }
</style>
