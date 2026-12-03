<script lang="ts">
  import type { Instance } from "../lib/bridge";
  import { app } from "../lib/app.svelte";
  import Icon from "./Icon.svelte";

  let { inst, size = "", server }: { inst: Instance; size?: "" | "sm" | "lg"; server?: string } = $props();
  const st = $derived(app.games[inst.id]);
</script>

{#if st === "running"}
  <div class="group">
    <span class="btn running {size}" title="The game is running"><span class="dot on"></span>Running</span>
    <button class="btn danger {size} icon" aria-label="Stop {inst.name}" title="Stop the game" onclick={(e) => { e.stopPropagation(); app.stop(inst); }}>
      <Icon name="stop" size={size === "sm" ? 13 : 15} />
    </button>
  </div>
{:else if st === "launching"}
  <span class="btn starting {size}"><span class="spin small"></span>Starting…</span>
{:else}
  <button class="btn play {size}" onclick={(e) => { e.stopPropagation(); app.launch(inst, server); }}>
    <Icon name="play" size={size === "lg" ? 18 : size === "sm" ? 14 : 16} fill /> Play
  </button>
{/if}

<style>
  .group { display: inline-flex; gap: 6px; }
  .running { background: rgba(61, 220, 151, 0.14); border-color: rgba(61, 220, 151, 0.4); color: #9cf0c9; cursor: default; }
  .running:hover { background: rgba(61, 220, 151, 0.14); }
  .running:active { transform: none; }
  .starting { background: rgba(91, 140, 255, 0.14); border-color: rgba(91, 140, 255, 0.4); color: #b9cbff; cursor: progress; }
  .spin.small { width: 14px; height: 14px; border-width: 2px; }
</style>
