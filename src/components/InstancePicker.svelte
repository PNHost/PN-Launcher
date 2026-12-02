<script lang="ts">
  import type { Instance } from "../lib/bridge";
  import { app } from "../lib/app.svelte";
  import { LOADER_LABEL } from "../lib/format";
  import Modal from "./Modal.svelte";
  import Icon from "./Icon.svelte";
  import CreateInstance from "./CreateInstance.svelte";

  let { title = "Choose an instance", subtitle = "", versions = [], loaders = [], onpick, onclose, createPreset }: {
    title?: string;
    subtitle?: string;
    versions?: string[];
    loaders?: string[];
    onpick: (i: Instance) => void;
    onclose: () => void;
    createPreset?: { name?: string; version?: string; loader?: string };
  } = $props();

  let creating = $state(false);

  function compatible(i: Instance) {
    const vOk = !versions.length || (i.mc_version ? versions.includes(i.mc_version) : false);
    const lOk = !loaders.length || (i.loader ? loaders.includes(i.loader) : loaders.includes("vanilla"));
    return vOk && lOk;
  }
  const sorted = $derived([...app.instances].sort((a, b) => Number(compatible(b)) - Number(compatible(a))));
</script>

{#if creating}
  <CreateInstance preset={createPreset} onclose={() => (creating = false)} oncreated={(i) => { creating = false; onpick(i); }} />
{:else}
  <Modal {title} {onclose} width={520}>
    {#if subtitle}<p class="muted" style="margin-bottom:14px">{subtitle}</p>{/if}
    <div class="list">
      {#each sorted as i (i.id)}
        {@const ok = compatible(i)}
        <button class="opt" class:warn={!ok} onclick={() => onpick(i)}>
          <div class="ib">{(i.name[0] ?? "?").toUpperCase()}</div>
          <div class="meta">
            <div class="clamp-1" style="font-weight:650">{i.name}</div>
            <div class="dim">{i.mc_version ?? "?"} · {i.loader ? LOADER_LABEL[i.loader] : "Vanilla"}</div>
          </div>
          {#if !ok}<span class="chip amber">May not match</span>{:else}<span class="chip green">Compatible</span>{/if}
          <Icon name="right" size={16} />
        </button>
      {:else}
        <div class="dim" style="padding:10px 0">You don't have any instances yet.</div>
      {/each}
    </div>
    <button class="btn primary" style="width:100%;margin-top:14px" onclick={() => (creating = true)}>
      <Icon name="plus" size={16} /> New instance{createPreset?.version ? ` for ${createPreset.version}` : ""}
    </button>
  </Modal>
{/if}

<style>
  .list { display: grid; gap: 8px; max-height: 360px; overflow-y: auto; }
  .opt { display: flex; align-items: center; gap: 12px; padding: 10px 12px; border-radius: 12px; border: 1px solid var(--border); background: var(--surface); color: var(--text); text-align: left; cursor: pointer; font: inherit; transition: all 0.2s var(--ease); }
  .opt:hover { border-color: rgba(91, 140, 255, 0.5); background: rgba(91, 140, 255, 0.08); transform: translateX(3px); }
  .opt.warn { opacity: 0.75; }
  .meta { flex: 1; min-width: 0; }
  .meta .dim { font-size: 12px; margin-top: 2px; }
  .ib { width: 38px; height: 38px; border-radius: 10px; display: grid; place-items: center; font-weight: 800; background: linear-gradient(135deg, #2a3a6e, #3b2a6e); flex: none; }
</style>
