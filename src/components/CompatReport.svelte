<script lang="ts">
  // Mod compatibility report for an instance, with one-click fixes.
  import { slide } from "svelte/transition";
  import { app } from "../lib/app.svelte";
  import { api, type CompatReport, type CompatIssue, type ContentFile, type Instance } from "../lib/bridge";
  import { fixDependency, fixClash, fixGameVersion } from "../lib/fixmods";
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

  /** Install a dependency version the dependent mod accepts (author-pinned build first), verified. */
  async function getDependency(issue: CompatIssue) {
    busy = issue.file + issue.needs;
    try {
      app.toast(await fixDependency(inst, files ?? [], issue), "success");
      onchanged();
    } catch (e) {
      const msg = String((e as any)?.message ?? e);
      if (msg.startsWith("NOT_FOUND:")) onsearch(msg.slice(10));
      else app.error(e);
      onchanged();
    } finally {
      busy = null;
    }
  }

  /** A mod built for another Minecraft version: get its build for this one. */
  async function getGameVersion(issue: CompatIssue) {
    busy = "g" + issue.file;
    try {
      app.toast(await fixGameVersion(inst, files ?? [], issue), "success");
    } catch (e) {
      const msg = String((e as any)?.message ?? e);
      if (msg.startsWith("NOT_FOUND:")) onsearch(msg.slice(10));
      else app.error(e);
    } finally {
      busy = null;
      onchanged();
    }
  }

  /** Find versions of the two clashing mods that work together. */
  async function findCompatible(issue: CompatIssue) {
    busy = "c" + issue.file;
    try {
      app.toast(await fixClash(inst, files ?? [], issue), "success");
    } catch (e) {
      app.error(e);
    } finally {
      busy = null;
      onchanged();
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
                  {#if busy === i.file + i.needs}<div class="spin small"></div> Finding the right version…{:else}<Icon name="download" size={13} /> Get {i.needs === "fabric-api" ? "Fabric API" : i.needs}{/if}
                </button>
              {/if}
              {#if i.kind === "minecraft"}
                <button class="btn primary sm" disabled={!!busy} onclick={() => getGameVersion(i)}>
                  {#if busy === "g" + i.file}<div class="spin small"></div> Finding it…{:else}<Icon name="download" size={13} /> Get version for {inst.mc_version}{/if}
                </button>
              {/if}
              {#if i.kind === "duplicate" && i.other_file}
                <button class="btn sm" disabled={!!busy} onclick={() => remove(i.other_file!)}>Remove {i.other_file}</button>
                <button class="btn sm" disabled={!!busy} onclick={() => remove(i.file)}>Remove {i.file}</button>
              {:else if (i.kind === "breaks" || i.kind === "conflicts") && i.other_file}
                <button class="btn primary sm" disabled={!!busy} onclick={() => findCompatible(i)}>
                  {#if busy === "c" + i.file}<div class="spin small"></div> Trying versions…{:else}<Icon name="refresh" size={13} /> Find compatible versions{/if}
                </button>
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
