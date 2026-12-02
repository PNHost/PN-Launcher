<script lang="ts">
  import { windowAction } from "../lib/bridge";
  import Icon from "./Icon.svelte";
</script>

<header class="titlebar" data-tauri-drag-region>
  <div class="brand" data-tauri-drag-region>
    <img src="/logo.png" alt="" width="18" height="18" />
    <span data-tauri-drag-region>PN Launcher</span>
  </div>
  <div class="spacer" data-tauri-drag-region></div>
  <div class="controls">
    <button aria-label="Minimize" onclick={() => windowAction("minimize")}><Icon name="minus" size={14} /></button>
    <button aria-label="Maximize" onclick={() => windowAction("maximize")}><Icon name="square" size={12} /></button>
    <button aria-label="Close" class="close" onclick={() => windowAction("close")}><Icon name="x" size={14} /></button>
  </div>
</header>

<style>
  .titlebar { position: relative; z-index: 50; height: 38px; display: flex; align-items: center; padding-left: 14px; }
  .brand { display: flex; align-items: center; gap: 8px; font-size: 12px; font-weight: 700; color: var(--text-2); letter-spacing: 0.04em; }
  .brand img { border-radius: 5px; }
  .spacer { flex: 1; height: 100%; }
  .controls { display: flex; height: 100%; }
  .controls button { width: 46px; height: 100%; border: 0; background: transparent; color: var(--text-2); display: grid; place-items: center; cursor: pointer; transition: background 0.15s, color 0.15s; }
  .controls button:hover { background: rgba(255, 255, 255, 0.07); color: var(--text); }
  .controls button.close:hover { background: #e5484d; color: white; }
</style>
