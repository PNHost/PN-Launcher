<script lang="ts">
  // Every server.properties setting plus the server icon, for a server on this PC or on the panel.
  import { app } from "../lib/app.svelte";
  import { motd as motdHtml } from "../lib/format";
  import type { PluginTarget } from "../lib/plugins";
  import { SCHEMA, GROUPS, parseProps, applyProps, readProps, writeProps, readIcon, writeIcon, toServerIcon, type PropDef } from "../lib/serverprops";
  import Icon from "./Icon.svelte";

  let { target, live = false, onsaved }: { target: PluginTarget; live?: boolean; onsaved?: () => void } = $props();

  let text = $state<string | null | undefined>(undefined);
  let orig = $state(new Map<string, string>());
  let values = $state<Record<string, string>>({});
  let icon = $state<string | null | undefined>(undefined);
  let iconBusy = $state(false);
  let saving = $state(false);
  let filter = $state("");
  let onlyChanged = $state(false);
  let reveal = $state<Record<string, boolean>>({});
  let fileInput = $state<HTMLInputElement>();
  let motdEl = $state<HTMLTextAreaElement>();
  let dragging = $state(false);

  const KNOWN = new Set(SCHEMA.map((p) => p.key));
  const base = (p: PropDef) => orig.get(p.key) ?? p.def;
  const others = $derived([...orig.keys()].filter((k) => !KNOWN.has(k)).map((k): PropDef => ({ key: k, label: k, type: /^(true|false)$/.test(orig.get(k)!) ? "bool" : "text", def: orig.get(k)!, help: "", group: "Other" })));
  const all = $derived([...SCHEMA, ...others]);
  const changed = $derived(all.filter((p) => values[p.key] !== base(p)).map((p) => p.key));
  const invalid = $derived(all.filter((p) => p.type === "int" && !validInt(p, values[p.key])).map((p) => p.key));

  function validInt(p: PropDef, v: string) {
    if (!/^-?\d+$/.test(v.trim())) return false;
    const n = Number(v);
    return (p.min == null || n >= p.min) && (p.max == null || n <= p.max);
  }

  async function load() {
    text = undefined;
    icon = undefined;
    try {
      text = await readProps(target);
    } catch (e) {
      app.error(e);
      text = null;
    }
    orig = parseProps(text ?? "");
    values = Object.fromEntries([...SCHEMA.map((p) => [p.key, orig.get(p.key) ?? p.def]), ...[...orig].filter(([k]) => !KNOWN.has(k))]);
    icon = await readIcon(target).catch(() => null);
  }
  $effect(() => {
    void target.id;
    load();
  });

  async function save() {
    if (invalid.length) return app.toast(`Check ${invalid.join(", ")}: the number is out of range.`, "error");
    saving = true;
    try {
      const changes = Object.fromEntries(changed.map((k) => [k, values[k].trim() === values[k] || k === "motd" ? values[k] : values[k].trim()]));
      const next = applyProps(text ?? "", changes);
      await writeProps(target, next);
      text = next;
      orig = parseProps(next);
      app.toast(live ? "Saved. Restart the server to apply." : "Settings saved", "success");
      onsaved?.();
    } catch (e) {
      app.error(e);
    } finally {
      saving = false;
    }
  }
  function revert() {
    for (const p of all) values[p.key] = base(p);
  }

  async function pickIcon(file?: File | null) {
    if (!file) return;
    iconBusy = true;
    try {
      const png = await toServerIcon(file);
      await writeIcon(target, png);
      icon = png;
      app.toast(live ? "Icon changed. Players see it after a restart." : "Server icon changed", "success");
    } catch (e) {
      app.error(e);
    } finally {
      iconBusy = false;
      if (fileInput) fileInput.value = "";
    }
  }
  async function removeIcon() {
    iconBusy = true;
    try {
      await writeIcon(target, null);
      icon = null;
    } catch (e) {
      app.error(e);
    } finally {
      iconBusy = false;
    }
  }

  const COLORS = "0123456789abcdef".split("");
  const HEX: Record<string, string> = { "0": "#000", "1": "#00a", "2": "#0a0", "3": "#0aa", "4": "#a00", "5": "#a0a", "6": "#fa0", "7": "#aaa", "8": "#555", "9": "#55f", a: "#5f5", b: "#5ff", c: "#f55", d: "#f5f", e: "#ff5", f: "#fff" };
  function insertCode(c: string) {
    const el = motdEl;
    const v = values.motd ?? "";
    const at = el?.selectionStart ?? v.length;
    values.motd = v.slice(0, at) + "§" + c + v.slice(el?.selectionEnd ?? at);
    requestAnimationFrame(() => { el?.focus(); el?.setSelectionRange(at + 2, at + 2); });
  }

  const match = (p: PropDef) => {
    if (onlyChanged && !changed.includes(p.key)) return false;
    const f = filter.trim().toLowerCase();
    return !f || p.key.includes(f) || p.label.toLowerCase().includes(f) || p.help.toLowerCase().includes(f);
  };
  const groups = $derived([...GROUPS, "Other"].map((g) => ({ name: g, items: all.filter((p) => p.group === g && match(p)) })).filter((g) => g.items.length));
</script>

{#if text === undefined}
  <div class="skeleton" style="height:96px;margin-bottom:12px"></div>
  <div class="skeleton" style="height:300px"></div>
{:else}
  <div class="preview" class:drag={dragging}
    role="group" aria-label="Server list preview"
    ondragover={(e) => { e.preventDefault(); dragging = true; }} ondragleave={() => (dragging = false)}
    ondrop={(e) => { e.preventDefault(); dragging = false; pickIcon(e.dataTransfer?.files?.[0]); }}>
    <button class="ico" title="Change icon (64×64 PNG; other images are cropped and resized)" onclick={() => fileInput?.click()} disabled={iconBusy}>
      {#if icon === undefined || iconBusy}<div class="spin"></div>
      {:else if icon}<img src="data:image/png;base64,{icon}" alt="Server icon" />
      {:else}<Icon name="image" size={24} />{/if}
      <span class="ov"><Icon name="image" size={16} /></span>
    </button>
    <div class="ptext">
      <div class="row"><b class="clamp-1">{target.name}</b><span class="spacer"></span><span class="dim small mono">0/{values["max-players"] || "20"}</span></div>
      <div class="motd mono">{@html motdHtml(values.motd) || '<span class="dim">A Minecraft Server</span>'}</div>
    </div>
    <div class="pacts">
      <button class="btn sm" onclick={() => fileInput?.click()} disabled={iconBusy}><Icon name="image" size={14} /> {icon ? "Change icon" : "Add icon"}</button>
      {#if icon}<button class="btn ghost sm" onclick={removeIcon} disabled={iconBusy}>Remove</button>{/if}
    </div>
    <input type="file" accept="image/png,image/jpeg,image/webp,image/gif" hidden bind:this={fileInput} onchange={(e) => pickIcon(e.currentTarget.files?.[0])} />
  </div>

  {#if text === null}
    <div class="note dim small"><Icon name="file" size={14} /> There's no server.properties yet. These are the defaults; saving creates the file with the ones you change.</div>
  {/if}

  <div class="bar row">
    <div class="search"><Icon name="search" size={14} /><input class="input sm" placeholder="Search {all.length} settings" bind:value={filter} /></div>
    <label class="row only small"><input type="checkbox" bind:checked={onlyChanged} /> Changed only</label>
    <span class="spacer"></span>
    {#if changed.length}
      <span class="chip accent">{changed.length} unsaved</span>
      <button class="btn ghost sm" onclick={revert}>Undo</button>
    {/if}
    <button class="btn primary sm" disabled={saving || !changed.length || invalid.length > 0} onclick={save}>{#if saving}<div class="spin"></div>{:else}<Icon name="check" size={14} />{/if} Save</button>
  </div>

  <div class="groups">
    {#each groups as g (g.name)}
      <section>
        <h4>{g.name}{#if g.name === "Other"}<span class="dim small"> · added by the server software or plugins</span>{/if}</h4>
        <div class="grid">
          {#each g.items as p (p.key)}
            {@const v = values[p.key] ?? ""}
            <div class="prop" class:mod={changed.includes(p.key)} class:wide={p.key === "motd"} class:bad={invalid.includes(p.key)}>
              <div class="lbl">
                <div class="row" style="gap:6px"><span class="name">{p.label}</span>{#if p.label !== p.key}<span class="key mono">{p.key}</span>{/if}</div>
                {#if p.help}<div class="help dim">{p.help}</div>{/if}
              </div>
              <div class="ctl">
                {#if p.type === "bool"}
                  <label class="switch"><input type="checkbox" checked={v === "true"} onchange={(e) => (values[p.key] = String(e.currentTarget.checked))} /><span></span></label>
                {:else if p.type === "enum"}
                  <select class="input sm" bind:value={values[p.key]}>
                    {#if !p.options!.some(([o]) => o === v)}<option value={v}>{v || "(empty)"}</option>{/if}
                    {#each p.options! as [o, l]}<option value={o}>{l}</option>{/each}
                  </select>
                {:else if p.key === "motd"}
                  <div class="motdedit">
                    <textarea class="input sm mono" rows="2" maxlength="300" bind:this={motdEl} bind:value={values.motd}></textarea>
                    <div class="codes">
                      {#each COLORS as c}<button class="cdot" style="background:{HEX[c]}" title="§{c}" aria-label="Colour {c}" onclick={() => insertCode(c)}></button>{/each}
                      <button class="cfmt" title="Bold §l" onclick={() => insertCode("l")}><b>B</b></button>
                      <button class="cfmt" title="Italic §o" onclick={() => insertCode("o")}><i>I</i></button>
                      <button class="cfmt" title="Underline §n" onclick={() => insertCode("n")}><u>U</u></button>
                      <button class="cfmt" title="Reset §r" onclick={() => insertCode("r")}>R</button>
                    </div>
                  </div>
                {:else if p.type === "secret"}
                  <div class="row" style="gap:4px">
                    <input class="input sm mono" type={reveal[p.key] ? "text" : "password"} autocomplete="off" bind:value={values[p.key]} />
                    <button class="btn ghost sm icon" aria-label={reveal[p.key] ? "Hide" : "Show"} onclick={() => (reveal[p.key] = !reveal[p.key])}><Icon name="key" size={13} /></button>
                  </div>
                {:else}
                  <input class="input sm" class:mono={p.type === "int"} inputmode={p.type === "int" ? "numeric" : undefined} placeholder={p.def || ""} bind:value={values[p.key]} />
                {/if}
                {#if p.group !== "Other" && v !== p.def}
                  <button class="reset" title="Reset to default ({p.def || "empty"})" aria-label="Reset {p.label} to default" onclick={() => (values[p.key] = p.def)}><Icon name="refresh" size={12} /></button>
                {/if}
              </div>
            </div>
          {/each}
        </div>
      </section>
    {:else}
      <div class="dim" style="padding:16px">No settings match “{filter}”.</div>
    {/each}
  </div>
{/if}

<style>
  .small { font-size: 12px; }
  .preview { display: flex; align-items: center; gap: 14px; padding: 12px; margin-bottom: 12px; border-radius: 12px; background: #0b0d14; border: 1px dashed transparent; transition: border-color 0.2s; flex-wrap: wrap; }
  .preview.drag { border-color: var(--accent); }
  .ico { position: relative; width: 64px; height: 64px; flex: none; display: grid; place-items: center; border-radius: 6px; border: 1px solid var(--border); background: rgba(255, 255, 255, 0.04); color: var(--text-3); cursor: pointer; padding: 0; overflow: hidden; }
  .ico img { width: 64px; height: 64px; image-rendering: pixelated; }
  .ico .ov { position: absolute; inset: 0; display: grid; place-items: center; background: rgba(0, 0, 0, 0.55); color: white; opacity: 0; transition: opacity 0.15s; }
  .ico:hover .ov { opacity: 1; }
  .ptext { flex: 1; min-width: 200px; display: grid; gap: 4px; }
  .motd { font-size: 13px; line-height: 1.4; color: #aaa; white-space: pre-wrap; word-break: break-word; min-height: 36px; }
  .pacts { display: flex; gap: 6px; }
  .note { display: flex; align-items: center; gap: 8px; padding: 10px 12px; margin-bottom: 10px; border-radius: 10px; background: rgba(91, 140, 255, 0.08); }
  .bar { gap: 8px; margin-bottom: 10px; flex-wrap: wrap; position: sticky; top: 0; z-index: 1; }
  .search { position: relative; flex: 0 1 260px; min-width: 160px; }
  .search :global(svg) { position: absolute; left: 10px; top: 9px; color: var(--text-3); }
  .search input { padding-left: 30px; width: 100%; }
  .only { gap: 6px; color: var(--text-2); cursor: pointer; }
  .only input { accent-color: var(--accent); }
  .groups { display: grid; gap: 16px; max-height: 520px; overflow-y: auto; padding: 2px 4px 2px 2px; }
  h4 { margin: 0 0 8px; font-size: 12px; letter-spacing: 0.06em; text-transform: uppercase; color: var(--text-2); }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(330px, 1fr)); gap: 6px; }
  .prop { display: flex; align-items: center; gap: 12px; padding: 8px 10px 8px 12px; min-height: 50px; border-radius: 10px; background: var(--surface); border: 1px solid transparent; }
  .prop:hover { border-color: var(--border); }
  .prop.mod { border-color: rgba(91, 140, 255, 0.45); }
  .prop.bad { border-color: rgba(248, 113, 113, 0.7); }
  .prop.wide { grid-column: 1 / -1; flex-direction: column; align-items: stretch; gap: 8px; }
  .lbl { flex: 1; min-width: 0; display: grid; gap: 2px; }
  .name { font-size: 13px; color: var(--text); }
  .key { font-size: 10.5px; color: var(--text-3); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .help { font-size: 11.5px; line-height: 1.4; }
  .ctl { display: flex; align-items: center; gap: 6px; flex: none; }
  .ctl .input { width: 160px; height: 30px; font-size: 12.5px; }
  .ctl select.input { width: 170px; }
  .wide .ctl { flex: none; align-items: flex-start; }
  .motdedit { flex: 1; display: grid; gap: 6px; }
  .ctl .motdedit textarea { width: 100%; height: auto; min-height: 52px; resize: vertical; padding: 8px 10px; line-height: 1.4; }
  .codes { display: flex; gap: 4px; flex-wrap: wrap; align-items: center; }
  .cdot { width: 16px; height: 16px; border-radius: 4px; border: 1px solid rgba(255, 255, 255, 0.2); cursor: pointer; padding: 0; }
  .cfmt { height: 18px; min-width: 20px; border-radius: 4px; border: 1px solid var(--border); background: var(--surface); color: var(--text-2); font-size: 11px; cursor: pointer; padding: 0 4px; }
  .reset { order: -1; width: 22px; height: 22px; border-radius: 50%; display: grid; place-items: center; border: 1px solid var(--border); background: var(--bg-2, #151a28); color: var(--text-3); cursor: pointer; padding: 0; opacity: 0; transition: opacity 0.15s; }
  .prop:hover .reset { opacity: 1; }
  .switch { position: relative; width: 34px; height: 20px; flex: none; cursor: pointer; }
  .switch input { opacity: 0; width: 0; height: 0; position: absolute; }
  .switch span { position: absolute; inset: 0; border-radius: 20px; background: rgba(255, 255, 255, 0.12); transition: background 0.2s; }
  .switch span::after { content: ""; position: absolute; top: 3px; left: 3px; width: 14px; height: 14px; border-radius: 50%; background: white; transition: transform 0.2s var(--ease); }
  .switch input:checked + span { background: var(--accent); }
  .switch input:checked + span::after { transform: translateX(14px); }
  @media (max-width: 700px) { .grid { grid-template-columns: minmax(0, 1fr); } .ctl .input, .ctl select.input { width: 130px; } }
</style>
