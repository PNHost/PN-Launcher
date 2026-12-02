<script lang="ts">
  import { flip } from "svelte/animate";
  import { fly } from "svelte/transition";
  import { app } from "../lib/app.svelte";
  import Icon from "./Icon.svelte";

  const icons = { info: "sparkles", success: "check", error: "x" } as const;
  const dl = $derived(Object.values(app.downloads));
</script>

<div class="stack">
  {#each dl as d (d.job)}
    <div class="toast dl" animate:flip={{ duration: 300 }} in:fly={{ x: 40, duration: 300 }} out:fly={{ x: 40, duration: 250 }}>
      <div class="row">
        {#if d.stage === "done"}<Icon name="check" size={16} />{:else if d.stage === "error"}<Icon name="x" size={16} />{:else}<div class="spin"></div>{/if}
        <div class="clamp-1" style="flex:1">{d.label}</div>
        <span class="dim">
          {#if d.stage === "installing"}{d.done}/{d.total}{:else if d.stage === "prism"}Opened in Prism{:else if d.total}{Math.round((d.done / d.total) * 100)}%{/if}
        </span>
      </div>
      <div class="bar"><div style="width:{d.total ? Math.min(100, (d.done / d.total) * 100) : d.stage === 'done' ? 100 : 30}%" class:indet={!d.total && d.stage !== "done"}></div></div>
    </div>
  {/each}
  {#each app.toasts as t (t.id)}
    <div class="toast {t.kind}" animate:flip={{ duration: 300 }} in:fly={{ x: 40, duration: 300 }} out:fly={{ x: 40, duration: 250 }}>
      <div class="ic"><Icon name={icons[t.kind]} size={15} /></div>
      <div class="msg">{t.text}</div>
      {#if t.action}
        <button class="btn sm" onclick={() => { t.action!.run(); app.dismiss(t.id); }}>{t.action.label}</button>
      {/if}
      <button class="btn ghost sm icon" aria-label="Dismiss" onclick={() => app.dismiss(t.id)}><Icon name="x" size={14} /></button>
    </div>
  {/each}
</div>

<style>
  .stack { position: fixed; right: 20px; bottom: 20px; z-index: 120; display: flex; flex-direction: column; gap: 10px; width: 360px; }
  .toast { display: flex; align-items: center; gap: 10px; padding: 12px 12px 12px 14px; border-radius: 14px; background: rgba(20, 27, 50, 0.92); border: 1px solid var(--border-strong); box-shadow: var(--shadow); backdrop-filter: blur(16px); font-size: 13px; }
  .msg { flex: 1; line-height: 1.4; user-select: text; }
  .ic { width: 26px; height: 26px; border-radius: 8px; display: grid; place-items: center; flex: none; background: rgba(91, 140, 255, 0.2); color: #b9cbff; }
  .success .ic { background: rgba(61, 220, 151, 0.18); color: var(--green); }
  .error .ic { background: rgba(255, 91, 122, 0.18); color: var(--red); }
  .error { border-color: rgba(255, 91, 122, 0.35); }
  .dl { flex-direction: column; align-items: stretch; gap: 9px; }
  .dl .row { gap: 10px; }
  .bar { height: 5px; border-radius: 5px; background: rgba(255, 255, 255, 0.08); overflow: hidden; }
  .bar div { height: 100%; background: var(--grad); border-radius: 5px; transition: width 0.3s var(--ease); }
  .bar .indet { animation: indet 1.2s ease-in-out infinite; }
  @keyframes indet { 0% { transform: translateX(-100%); } 100% { transform: translateX(350%); } }
</style>
