<script lang="ts">
  import type { Snippet } from "svelte";
  import { fade, scale } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import Icon from "./Icon.svelte";

  let { title, onclose, width = 560, children, footer }: {
    title?: string; onclose: () => void; width?: number; children: Snippet; footer?: Snippet;
  } = $props();

  /** Render at the end of <body> so page headers/cards (which create their own layers) never cover it. */
  function portal(node: HTMLElement) {
    document.body.appendChild(node);
    return { destroy: () => node.remove() };
  }

  function key(e: KeyboardEvent) {
    if (e.key === "Escape") onclose();
  }
</script>

<svelte:window onkeydown={key} />

<div class="backdrop" use:portal transition:fade={{ duration: 180 }} onclick={onclose} role="presentation"></div>
<div class="wrap" use:portal role="presentation">
  <div class="modal" style="width:min({width}px, 100% - 40px)" role="dialog" aria-modal="true" aria-label={title}
    transition:scale={{ duration: 260, start: 0.94, easing: cubicOut }}>
    {#if title}
      <div class="head">
        <h2>{title}</h2>
        <button class="btn ghost sm icon" aria-label="Close" onclick={onclose}><Icon name="x" size={16} /></button>
      </div>
    {/if}
    <div class="body">{@render children()}</div>
    {#if footer}<div class="foot">{@render footer()}</div>{/if}
  </div>
</div>

<style>
  .backdrop { position: fixed; inset: 0; z-index: 90; background: rgba(3, 5, 12, 0.66); backdrop-filter: blur(6px); }
  .wrap { position: fixed; inset: 0; z-index: 91; display: grid; place-items: center; pointer-events: none; }
  .modal { pointer-events: auto; max-height: calc(100vh - 80px); display: flex; flex-direction: column; background: linear-gradient(180deg, rgba(24, 32, 58, 0.97), rgba(14, 19, 36, 0.97)); border: 1px solid var(--border-strong); border-radius: 20px; box-shadow: 0 30px 90px rgba(0, 0, 0, 0.6), 0 0 0 1px rgba(91, 140, 255, 0.08); overflow: hidden; }
  .head { display: flex; align-items: center; justify-content: space-between; padding: 18px 20px 6px 24px; }
  .body { padding: 12px 24px 22px; overflow-y: auto; }
  .foot { display: flex; justify-content: flex-end; gap: 10px; padding: 14px 24px; border-top: 1px solid var(--border); background: rgba(0, 0, 0, 0.2); }
</style>
