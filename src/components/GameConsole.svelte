<script lang="ts">
  // Built-in game console: live game log, older logs and crash reports — replaces Prism's console.
  import { onMount, onDestroy, tick } from "svelte";
  import { fly } from "svelte/transition";
  import { app } from "../lib/app.svelte";
  import { api, type Instance, type LogEntry } from "../lib/bridge";
  import { esc, bytes, ago } from "../lib/format";
  import Icon from "./Icon.svelte";

  let { inst, openCrash = null }: { inst: Instance; openCrash?: string | null } = $props();

  let lines = $state<string[]>([]);
  let offset = 0;
  let filter = $state("");
  let level = $state<"all" | "warn" | "error">("all");
  let follow = $state(true);
  let view = $state<{ kind: string; name: string; text: string } | null>(null);
  let logs = $state<LogEntry[]>([]);
  let box = $state<HTMLDivElement>();
  let timer: ReturnType<typeof setInterval>;
  const MAX = 5000;

  async function poll() {
    try {
      const c = await api.gameLog(inst.id, offset);
      if (c.reset) lines = [];
      offset = c.offset;
      if (c.text) {
        const add = c.text.replace(/\r/g, "").split("\n").filter((l) => l.length);
        lines = [...lines, ...add].slice(-MAX);
        if (follow && !view) {
          await tick();
          box?.scrollTo({ top: box.scrollHeight });
        }
      }
    } catch {}
  }

  async function loadLogs() {
    logs = await api.listLogs(inst.id).catch(() => []);
  }

  async function openLog(l: { kind: string; name: string }) {
    try {
      view = { ...l, text: await api.readLog(inst.id, l.kind, l.name) };
    } catch (e) {
      app.error(e);
    }
  }

  onMount(() => {
    poll();
    loadLogs();
    timer = setInterval(poll, 1000);
    if (openCrash) openLog({ kind: "crash", name: openCrash });
  });
  onDestroy(() => clearInterval(timer));

  const lvl = (l: string) => (/\/(ERROR|FATAL)\]|^\s*at |Exception|Caused by:/.test(l) ? "error" : /\/WARN\]/.test(l) ? "warn" : "info");
  const shownLines = $derived(
    (view ? view.text.split("\n") : lines).filter(
      (l) => (!filter || l.toLowerCase().includes(filter.toLowerCase())) && (level === "all" || (level === "warn" ? lvl(l) !== "info" : lvl(l) === "error")),
    ),
  );
  function fmt(l: string) {
    const e = esc(l);
    return e.replace(/^(\[[\d:.]+\])\s*(\[[^\]]+\])/, '<span class="t">$1</span> <span class="th">$2</span>');
  }
  function onScroll() {
    if (!box || view) return;
    follow = box.scrollHeight - box.scrollTop - box.clientHeight < 40;
  }
  async function copyAll() {
    await navigator.clipboard.writeText(shownLines.join("\n")).catch(() => {});
    app.toast("Copied to clipboard", "success");
  }
  const running = $derived(app.games[inst.id] === "running");
</script>

<div class="wrap">
  <div class="bar">
    {#if view}
      <button class="btn sm" onclick={() => (view = null)}><Icon name="left" size={14} /> Live log</button>
      <span class="chip {view.kind === 'crash' ? 'red' : ''}">{view.kind === "crash" ? "Crash report" : "Log"} · {view.name}</span>
    {:else}
      <span class="chip" class:green={running}><span class="dot" class:on={running}></span>{running ? "Live — game running" : "Last session"}</span>
    {/if}
    <div class="search">
      <Icon name="search" size={13} />
      <input class="input" placeholder="Filter" bind:value={filter} />
    </div>
    <div class="seg small">
      <button class:on={level === "all"} onclick={() => (level = "all")}>All</button>
      <button class:on={level === "warn"} onclick={() => (level = "warn")}>Warnings</button>
      <button class:on={level === "error"} onclick={() => (level = "error")}>Errors</button>
    </div>
    <span class="spacer"></span>
    <button class="btn sm" onclick={copyAll}><Icon name="copy" size={13} /> Copy</button>
    <button class="btn sm" onclick={() => api.openGameFolder(inst.id, view?.kind === "crash" ? "crash-reports" : "logs").catch((e) => app.error(e))}><Icon name="folder" size={13} /> Folder</button>
  </div>

  <div class="main">
    <div class="console mono" bind:this={box} onscroll={onScroll}>
      {#each shownLines as l, i (i)}
        <div class="line {lvl(l)}">{@html fmt(l)}</div>
      {:else}
        <div class="dim" style="padding:10px">{view ? "Empty file." : running ? "Waiting for the game to write its log…" : "No game log yet — press Play and it shows up here live."}</div>
      {/each}
    </div>
    <aside class="logs">
      <div class="lh"><b>Logs & crashes</b><button class="btn ghost sm icon" aria-label="Refresh" onclick={loadLogs}><Icon name="refresh" size={13} /></button></div>
      {#each logs.slice(0, 60) as l (l.kind + l.name)}
        <button class="lrow" class:on={view?.name === l.name} onclick={() => openLog(l)}>
          <Icon name={l.kind === "crash" ? "x" : "file"} size={13} />
          <div style="min-width:0;flex:1">
            <div class="clamp-1" class:crash={l.kind === "crash"}>{l.name}</div>
            <div class="dim tiny">{ago(l.modified)} · {bytes(l.size)}</div>
          </div>
        </button>
      {:else}
        <div class="dim tiny" style="padding:8px">Nothing yet.</div>
      {/each}
    </aside>
  </div>
  {#if !follow && !view}
    <button class="jump" transition:fly={{ y: 10, duration: 180 }} onclick={() => { follow = true; box?.scrollTo({ top: box.scrollHeight }); }}>
      <Icon name="up" size={13} /> Jump to latest
    </button>
  {/if}
</div>

<style>
  .wrap { position: relative; display: flex; flex-direction: column; gap: 10px; }
  .bar { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .search { position: relative; width: 180px; }
  .search :global(svg) { position: absolute; left: 11px; top: 12px; color: var(--text-3); }
  .search input { padding-left: 30px; height: 34px; }
  .seg.small button { height: 26px; padding: 0 10px; font-size: 12px; }
  .main { display: grid; grid-template-columns: 1fr 240px; gap: 10px; height: calc(100vh - 360px); min-height: 320px; }
  .console { overflow: auto; padding: 10px 12px; border-radius: 12px; background: #05070e; border: 1px solid var(--border); font-size: 12px; line-height: 1.55; user-select: text; white-space: pre-wrap; word-break: break-word; }
  .line.warn { color: #fde68a; }
  .line.error { color: #fca5a5; }
  .console :global(.t) { color: #6d7690; }
  .console :global(.th) { color: #8fb0ff; }
  .logs { overflow-y: auto; border-radius: 12px; border: 1px solid var(--border); background: var(--surface); padding: 6px; display: flex; flex-direction: column; gap: 2px; }
  .lh { display: flex; align-items: center; justify-content: space-between; padding: 4px 6px 6px; font-size: 12.5px; }
  .lrow { display: flex; align-items: center; gap: 8px; padding: 6px 8px; border: 0; border-radius: 8px; background: transparent; color: var(--text-2); font: 600 12px var(--font); text-align: left; cursor: pointer; }
  .lrow:hover, .lrow.on { background: var(--surface-2); color: var(--text); }
  .crash { color: #fca5a5; }
  .tiny { font-size: 11px; font-weight: 500; }
  .jump { position: absolute; right: 262px; bottom: 14px; display: inline-flex; align-items: center; gap: 6px; height: 30px; padding: 0 12px; border-radius: 999px; border: 0; background: var(--grad); color: white; font: 650 12px var(--font); cursor: pointer; box-shadow: var(--shadow); }
</style>
