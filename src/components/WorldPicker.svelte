<script lang="ts">
  // Pick one of an instance's worlds (for datapacks).
  import { api, fileUrl, type Instance, type World } from "../lib/bridge";
  import { ago } from "../lib/format";
  import Modal from "./Modal.svelte";
  import Icon from "./Icon.svelte";

  let { inst, title = "Choose a world", onpick, onclose }: { inst: Instance; title?: string; onpick: (world: string) => void; onclose: () => void } = $props();
  let worlds = $state<World[] | null>(null);
  $effect(() => {
    api.worlds(inst.id).then((w) => (worlds = w)).catch(() => (worlds = []));
  });
</script>

<Modal {title} width={480} {onclose}>
  <p class="muted" style="margin-bottom:12px">Datapacks belong to one world in <b style="color:var(--text)">{inst.name}</b>.</p>
  <div class="list">
    {#if worlds === null}
      {#each Array(3) as _}<div class="skeleton" style="height:56px;border-radius:12px"></div>{/each}
    {:else}
      {#each worlds as w (w.folder)}
        <button class="opt" onclick={() => onpick(w.folder)}>
          {#if w.icon && fileUrl(w.icon)}<img class="pixel" src={fileUrl(w.icon)} alt="" />{:else}<div class="ph"><Icon name="globe" size={18} /></div>{/if}
          <div style="flex:1;min-width:0"><b class="clamp-1">{w.folder}</b><div class="dim" style="font-size:12px">Played {ago(w.modified)}</div></div>
          <Icon name="right" size={16} />
        </button>
      {:else}
        <div class="dim" style="padding:12px 0">This instance has no worlds yet. Start the game, create a world, then add datapacks to it.</div>
      {/each}
    {/if}
  </div>
</Modal>

<style>
  .list { display: grid; gap: 8px; max-height: 360px; overflow-y: auto; }
  .opt { display: flex; align-items: center; gap: 12px; padding: 10px 12px; border-radius: 12px; border: 1px solid var(--border); background: var(--surface); color: var(--text); text-align: left; cursor: pointer; font: inherit; transition: all 0.2s var(--ease); }
  .opt:hover { border-color: rgba(91, 140, 255, 0.5); background: rgba(91, 140, 255, 0.08); transform: translateX(3px); }
  .opt img, .ph { width: 40px; height: 40px; border-radius: 8px; flex: none; }
  .ph { display: grid; place-items: center; background: var(--surface-2); color: var(--text-3); }
</style>
