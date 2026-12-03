<script lang="ts">
  // Mod compatibility report for an instance, with one-click fixes.
  import { slide } from "svelte/transition";
  import { app } from "../lib/app.svelte";
  import { api, type CompatReport, type CompatIssue, type ContentFile, type Instance } from "../lib/bridge";
  import { SOURCES, plan, versionFor, type Item } from "../lib/sources";
  import Icon from "./Icon.svelte";

  let { inst, files, onchanged, onsearch }: {
    inst: Instance;
    /** Re-checks whenever this list changes (after installs, removals, toggles). */
    files: ContentFile[] | null;
    onchanged: () => void;
    onsearch: (q: string) => void;
  } = $props();

  let report = $state<CompatReport | null>(null);
  let checking = $state(false);
  let open = $state(false);
  let busy = $state<string | null>(null);

  async function run() {
    checking = true;
    try {
      report = await api.checkMods(inst.id);
      if (report.issues.some((i) => i.severity === "error")) open = true;
    } catch {
      report = null;
    } finally {
      checking = false;
    }
  }
  $effect(() => {
    files;
    if (files) run();
  });

  const errors = $derived(report?.issues.filter((i) => i.severity === "error") ?? []);
  const warnings = $derived(report?.issues.filter((i) => i.severity === "warning") ?? []);

  async function act(key: string, fn: () => Promise<unknown>, done?: string) {
    busy = key;
    try {
      await fn();
      if (done) app.toast(done, "success");
      onchanged();
    } catch (e) {
      app.error(e);
    } finally {
      busy = null;
    }
  }

  /** Install a missing dependency: try the Modrinth project whose slug matches the mod id. */
  async function getDependency(issue: CompatIssue) {
    const id = issue.needs!;
    busy = issue.file + id;
    try {
      let item: Item | null = null;
      try {
        item = await SOURCES.modrinth.project(id);
      } catch {}
      const v = item && (await versionFor("mods", item, inst));
      if (!item || !v) {
        onsearch(id);
        return;
      }
      const existing = files ?? [];
      const have = new Set(existing.filter((f) => f.meta?.provider && f.meta.project_id).map((f) => `${f.meta!.provider}:${f.meta!.project_id}`));
      const entries = await plan("mods", [{ item, version: v }], inst, have);
      for (const e of entries) {
        const old = existing.find((f) => f.meta?.provider === e.item.source && f.meta?.project_id === e.item.id);
        if (old && e.meta) e.meta.replaces = old.raw;
        await api.installContent(inst.id, "mods", e.url, e.item.title, e.meta);
      }
      app.toast(`Installed ${item.title}${entries.length > 1 ? ` (+${entries.length - 1} more)` : ""}`, "success");
      onchanged();
    } catch (e) {
      app.error(e);
    } finally {
      busy = null;
    }
  }

  const disable = (file: string) => act("d" + file, () => api.toggleContent(inst.id, "mods", file, false), `Disabled ${file}`);
  const remove = (file: string) => act("r" + file, () => api.removeContent(inst.id, "mods", file), `Removed ${file}`);
</script>

{#if inst.loader}
  <div class="compat" class:bad={errors.length} class:warn={!errors.length && warnings.length} class:good={report && !report.issues.length}>
    <button class="head" onclick={() => (open = !open)} disabled={!report?.issues.length}>
      {#if checking && !report}
        <div class="spin small"></div> Checking mod compatibility…
      {:else if !report}
        <Icon name="x" size={15} /> Couldn't check compatibility.
      {:else if !report.issues.length}
        <Icon name="check" size={15} /> All {report.checked} mods are compatible with each other and Minecraft {inst.mc_version}.
      {:else}
        <Icon name={errors.length ? "x" : "key"} size={15} />
        {#if errors.length}{errors.length} problem{errors.length === 1 ? "" : "s"} will stop the game from starting{warnings.length ? `, ${warnings.length} warning${warnings.length === 1 ? "" : "s"}` : ""}{:else}{warnings.length} possible problem{warnings.length === 1 ? "" : "s"}{/if}
        <span class="spacer"></span><span class="more">{open ? "Hide" : "Show"}</span>
      {/if}
      {#if checking && report}<div class="spin small"></div>{/if}
    </button>
    {#if open && report?.issues.length}
      <div class="issues" transition:slide={{ duration: 200 }}>
        {#each report.issues as i (i.kind + i.file + (i.needs ?? "") + (i.other_file ?? ""))}
          <div class="issue {i.severity}">
            <div class="msg"><b>{i.mod_name}</b><span>{i.message}</span><code>{i.file}</code></div>
            <div class="fix">
              {#if (i.kind === "missing" || i.kind === "version") && i.needs}
                <button class="btn primary sm" disabled={!!busy} onclick={() => getDependency(i)}>
                  {#if busy === i.file + i.needs}<div class="spin small"></div>{:else}<Icon name="download" size={13} />{/if} Get {i.needs}
                </button>
              {/if}
              {#if i.kind === "duplicate" && i.other_file}
                <button class="btn sm" disabled={!!busy} onclick={() => remove(i.other_file!)}>Remove {i.other_file}</button>
                <button class="btn sm" disabled={!!busy} onclick={() => remove(i.file)}>Remove {i.file}</button>
              {:else if (i.kind === "breaks" || i.kind === "conflicts") && i.other_file}
                <button class="btn sm" disabled={!!busy} onclick={() => disable(i.file)}>Disable {i.mod_name}</button>
                <button class="btn sm" disabled={!!busy} onclick={() => disable(i.other_file!)}>Disable {i.other_file}</button>
              {:else}
                <button class="btn sm" disabled={!!busy} onclick={() => disable(i.file)}>Disable</button>
                <button class="btn ghost sm icon" disabled={!!busy} aria-label="Remove {i.file}" onclick={() => remove(i.file)}><Icon name="trash" size={13} /></button>
              {/if}
            </div>
          </div>
        {/each}
        <button class="btn ghost sm" style="justify-self:start" disabled={checking} onclick={run}><Icon name="refresh" size={13} /> Check again</button>
      </div>
    {/if}
  </div>
{/if}

<style>
  .compat { margin-bottom: 12px; border-radius: 12px; border: 1px solid var(--border); background: var(--surface); overflow: hidden; }
  .compat.good { border-color: rgba(61, 220, 151, 0.35); background: rgba(61, 220, 151, 0.07); }
  .compat.warn { border-color: rgba(245, 185, 66, 0.35); background: rgba(245, 185, 66, 0.07); }
  .compat.bad { border-color: rgba(255, 91, 122, 0.4); background: rgba(255, 91, 122, 0.07); }
  .head { width: 100%; display: flex; align-items: center; gap: 8px; padding: 10px 14px; border: 0; background: none; color: var(--text); font: 650 13px var(--font); text-align: left; cursor: pointer; }
  .head:disabled { cursor: default; }
  .good .head { color: #9cf0c9; }
  .warn .head { color: #fbd98e; }
  .bad .head { color: #ffb3c1; }
  .more { font-size: 12px; opacity: 0.8; }
  .issues { display: grid; gap: 8px; padding: 0 12px 12px; }
  .issue { display: flex; gap: 12px; align-items: center; padding: 10px 12px; border-radius: 10px; background: rgba(0, 0, 0, 0.22); border-left: 3px solid var(--red); }
  .issue.warning { border-left-color: var(--amber); }
  .msg { flex: 1; min-width: 0; display: grid; gap: 2px; font-size: 13px; }
  .msg span { color: var(--text-2); line-height: 1.4; }
  .msg code { font-family: var(--mono); font-size: 11px; color: var(--text-3); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .fix { display: flex; gap: 6px; flex-wrap: wrap; justify-content: flex-end; max-width: 50%; }
  .spin.small { width: 13px; height: 13px; border-width: 2px; }
</style>
