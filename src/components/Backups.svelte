<script lang="ts">
  // Backups for a server on this PC (zips in the launcher's data folder) or on the panel (panel backups).
  import { app } from "../lib/app.svelte";
  import { api, openUrl } from "../lib/bridge";
  import { bytes, ago } from "../lib/format";
  import { panelCall, type PluginTarget } from "../lib/plugins";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";

  let { target, running = false, stopped = true, limit = null }: {
    target: PluginTarget;
    /** The server is online (a local backup pauses saving while it copies the world). */
    running?: boolean;
    /** The server is fully stopped (needed to restore on this PC). */
    stopped?: boolean;
    /** Panel backup limit, if known. */
    limit?: number | null;
  } = $props();

  interface Item { id: string; name: string; size: number; created: number; status: "ok" | "progress" | "failed"; locked: boolean }

  let items = $state<Item[] | null>(null);
  let creating = $state(false);
  let restoreFor = $state<Item | null>(null);
  let deleteFor = $state<Item | null>(null);
  let truncate = $state(false);
  let working = $state<string | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;
  const local = $derived(target.kind === "local");
  const base = $derived(`/api/client/servers/${target.id}/backups`);

  async function load() {
    clearTimeout(timer);
    try {
      if (target.kind === "local") {
        items = (await api.serverBackups(target.id)).map((b) => ({ id: b.file, name: new Date(b.created).toLocaleString(), size: b.size, created: b.created, status: "ok", locked: false }));
      } else {
        const r = await panelCall<{ data: { attributes: any }[] }>("GET", base);
        items = r.data.map(({ attributes: a }) => ({
          id: a.uuid, name: a.name, size: a.bytes, created: Date.parse(a.created_at), locked: !!a.is_locked,
          status: !a.completed_at ? "progress" : a.is_successful ? "ok" : "failed",
        }));
        items.sort((a, b) => b.created - a.created);
        // Panel backups run in the background; check again until they finish.
        if (items.some((b) => b.status === "progress")) timer = setTimeout(load, 4000);
      }
    } catch (e) {
      app.error(e);
      items = [];
    }
  }
  $effect(() => {
    void target.id;
    items = null;
    load();
    return () => clearTimeout(timer);
  });

  async function create() {
    creating = true;
    try {
      if (target.kind === "local") {
        await api.createServerBackup(target.id);
        app.toast("Backup saved", "success");
      } else {
        await panelCall("POST", base, { name: `Launcher backup ${new Date().toLocaleString()}` });
        app.toast("Backup started. It keeps going in the background.", "success");
      }
      await load();
    } catch (e) {
      app.error(e);
    } finally {
      creating = false;
    }
  }

  async function restore(b: Item) {
    restoreFor = null;
    working = b.id;
    try {
      if (target.kind === "local") await api.restoreServerBackup(target.id, b.id);
      else await panelCall("POST", `${base}/${b.id}/restore`, { truncate });
      app.toast(local ? "Backup restored. Start the server to play it." : "Restoring. The panel stops the server while it puts the files back.", "success");
    } catch (e) {
      app.error(e);
    } finally {
      working = null;
    }
  }

  async function remove(b: Item) {
    deleteFor = null;
    working = b.id;
    try {
      if (target.kind === "local") await api.deleteServerBackup(target.id, b.id);
      else await panelCall("DELETE", `${base}/${b.id}`);
      await load();
    } catch (e) {
      app.error(e);
    } finally {
      working = null;
    }
  }

  async function toggleLock(b: Item) {
    try {
      await panelCall("POST", `${base}/${b.id}/lock`);
      await load();
    } catch (e) {
      app.error(e);
    }
  }

  async function download(b: Item) {
    try {
      const r = await panelCall<{ attributes: { url: string } }>("GET", `${base}/${b.id}/download`);
      openUrl(r.attributes.url);
    } catch (e) {
      app.error(e);
    }
  }

  const full = $derived(limit != null && items != null && items.length >= limit);
</script>

<div class="row" style="margin-bottom:10px;gap:8px;flex-wrap:wrap">
  <span class="dim small">
    {#if local}Saved on this PC with the world, settings, plugins and mods.{:else}Stored by the panel{limit != null ? ` · ${items?.length ?? 0} of ${limit} used` : ""}.{/if}
    {#if local && running} Saving pauses while the backup is made.{/if}
  </span>
  <span class="spacer"></span>
  {#if local}<button class="btn sm" onclick={() => api.openLocalServerFolder(target.id, "backups").catch(app.error)}><Icon name="folder" size={14} /> Backups folder</button>{/if}
  <button class="btn ghost sm icon" aria-label="Refresh" onclick={load}><Icon name="refresh" size={14} /></button>
  <button class="btn primary sm" disabled={creating || full} title={full ? "Delete a backup first; the panel's limit is reached." : ""} onclick={create}>
    {#if creating}<div class="spin"></div> Backing up{:else}<Icon name="plus" size={14} /> Back up now{/if}
  </button>
</div>

<div class="blist">
  {#if items === null}
    {#each Array(3) as _}<div class="skeleton" style="height:50px;border-radius:9px"></div>{/each}
  {:else}
    {#each items as b (b.id)}
      <div class="brow" class:busy={working === b.id}>
        <Icon name="archive" size={16} />
        <div style="flex:1;min-width:0">
          <div class="clamp-1">{b.name}</div>
          <div class="dim small">{ago(b.created)}{b.status === "ok" ? ` · ${bytes(b.size)}` : ""}</div>
        </div>
        {#if b.status === "progress"}<span class="chip amber"><div class="spin" style="width:10px;height:10px"></div> In progress</span>
        {:else if b.status === "failed"}<span class="chip red">Failed</span>
        {:else}
          {#if working === b.id}<div class="spin"></div>{/if}
          {#if !local}
            <button class="btn ghost sm icon" class:on={b.locked} aria-label={b.locked ? "Unlock backup" : "Lock backup"} title={b.locked ? "Locked: can't be deleted. Click to unlock." : "Lock so it can't be deleted"} onclick={() => toggleLock(b)}><Icon name="shield" size={14} /></button>
            <button class="btn ghost sm icon" aria-label="Download backup" onclick={() => download(b)}><Icon name="download" size={14} /></button>
          {/if}
          <button class="btn sm" disabled={!!working || (local && !stopped)} title={local && !stopped ? "Stop the server to restore" : ""} onclick={() => { truncate = false; restoreFor = b; }}><Icon name="restart" size={14} /> Restore</button>
        {/if}
        <button class="btn ghost sm icon" aria-label="Delete backup" disabled={!!working || b.locked || b.status === "progress"} onclick={() => (deleteFor = b)}><Icon name="trash" size={14} /></button>
      </div>
    {:else}
      <div class="empty-b">
        <Icon name="archive" size={26} />
        <div>No backups yet.</div>
        <div class="dim small">Make one before big changes like updating the server or adding plugins.</div>
      </div>
    {/each}
  {/if}
</div>

{#if restoreFor}
  {@const r = restoreFor}
  <Modal title="Restore this backup?" width={460} onclose={() => (restoreFor = null)}>
    <p class="muted" style="margin-top:0">{r.name} · {ago(r.created)}</p>
    {#if local}
      <p class="muted">The world, settings, plugins and mods in the backup replace the current ones. Changes made since the backup are lost, so make a new backup first if you might want them.</p>
    {:else}
      <p class="muted">The panel stops the server and puts the backup's files back. Changes made since the backup are lost.</p>
      <label class="row" style="gap:8px;cursor:pointer"><input type="checkbox" bind:checked={truncate} style="accent-color:var(--accent)" /> Delete all current files first</label>
    {/if}
    {#snippet footer()}
      <button class="btn ghost" onclick={() => (restoreFor = null)}>Cancel</button>
      <button class="btn primary" onclick={() => restore(r)}><Icon name="restart" size={14} /> Restore</button>
    {/snippet}
  </Modal>
{/if}

{#if deleteFor}
  {@const d = deleteFor}
  <Modal title="Delete this backup?" width={420} onclose={() => (deleteFor = null)}>
    <p class="muted">{d.name} ({bytes(d.size)}) is deleted for good. This can't be undone.</p>
    {#snippet footer()}
      <button class="btn ghost" onclick={() => (deleteFor = null)}>Cancel</button>
      <button class="btn danger" onclick={() => remove(d)}><Icon name="trash" size={14} /> Delete</button>
    {/snippet}
  </Modal>
{/if}

<style>
  .small { font-size: 12px; }
  .blist { display: grid; gap: 4px; max-height: 420px; overflow-y: auto; }
  .brow { display: flex; align-items: center; gap: 10px; padding: 6px 8px 6px 12px; min-height: 50px; border-radius: 9px; background: var(--surface); border: 1px solid transparent; }
  .brow:hover { border-color: var(--border); }
  .brow.busy { opacity: 0.7; }
  .btn.on { color: var(--accent); }
  .chip :global(.spin) { display: inline-block; margin-right: 4px; }
  .empty-b { display: grid; justify-items: center; gap: 8px; padding: 28px; color: var(--text-3); border-radius: 12px; border: 1px dashed var(--border); text-align: center; }
</style>
