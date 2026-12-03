<script lang="ts">
  import { fly, fade } from "svelte/transition";
  import { app } from "../lib/app.svelte";
  import { api, type McProfile } from "../lib/bridge";
  import { PN } from "../lib/pn";
  import Icon from "../components/Icon.svelte";
  import SkinView from "../components/SkinView.svelte";

  interface LibSkin { id: string; title: string; author?: string; model: "classic" | "slim"; preview_url: string; direct_url: string; skin_url: string }

  let uuid = $state<string | null>(null);
  let profile = $state<McProfile | null>(null);
  let loading = $state(false);
  let loadError = $state<string | null>(null);
  let busy = $state<string | null>(null);
  let model = $state<"classic" | "slim">("classic");
  let pending = $state<{ url: string; bytes: Uint8Array; name: string } | null>(null);
  let fileInput = $state<HTMLInputElement>();

  let q = $state("");
  let libModel = $state("");
  let lib = $state<LibSkin[] | null>(null);
  let libTotal = $state(0);

  app.refreshAccounts();
  const acc = $derived(app.accounts.find((a) => a.uuid === uuid) ?? null);
  const activeSkin = $derived(profile?.skins.find((s) => s.state === "ACTIVE") ?? null);
  const activeCape = $derived(profile?.capes.find((c) => c.state === "ACTIVE") ?? null);

  // Default to the account chosen for playing.
  $effect(() => {
    if (!uuid && app.account?.uuid) uuid = app.account.uuid;
  });

  async function loadProfile() {
    if (!uuid) return;
    const id = uuid;
    loading = true;
    loadError = null;
    try {
      const p = await api.mcProfile(id);
      if (id !== uuid) return;
      profile = p;
      const s = p.skins.find((x) => x.state === "ACTIVE");
      if (s) model = s.variant === "SLIM" ? "slim" : "classic";
    } catch (e) {
      if (id === uuid) { profile = null; loadError = String((e as any)?.message ?? e); }
    } finally {
      if (id === uuid) loading = false;
    }
  }
  $effect(() => {
    uuid;
    pending = null;
    loadProfile();
  });

  async function run(label: string, fn: () => Promise<McProfile>, done: string) {
    busy = label;
    try {
      profile = await fn();
      pending = null;
      app.toast(done, "success");
      app.refreshAccounts();
    } catch (e) {
      app.error(e);
    } finally {
      busy = null;
    }
  }

  async function pickFile(e: Event) {
    const f = (e.target as HTMLInputElement).files?.[0];
    (e.target as HTMLInputElement).value = "";
    if (!f) return;
    if (f.type !== "image/png" || f.size > 64 * 1024) return app.toast("Pick a skin PNG (64×64, under 64 KB).", "error");
    const bytes = new Uint8Array(await f.arrayBuffer());
    const url = URL.createObjectURL(f);
    const img = new Image();
    img.onload = () => {
      if (img.naturalWidth !== 64 || (img.naturalHeight !== 64 && img.naturalHeight !== 32)) {
        app.toast("Minecraft Java skins must be 64×64 (or old-style 64×32) pixels.", "error");
        URL.revokeObjectURL(url);
        return;
      }
      pending = { url, bytes, name: f.name };
    };
    img.src = url;
  }

  async function searchLib() {
    lib = null;
    try {
      const u = new URLSearchParams({ limit: "24", edition: "java" });
      if (q) u.set("q", q);
      if (libModel) u.set("model", libModel);
      const r = await fetch(`${PN}/api/skins?${u}`).then((r) => r.json());
      lib = r.skins ?? [];
      libTotal = r.total ?? 0;
    } catch {
      lib = [];
    }
  }
  let t: ReturnType<typeof setTimeout>;
  $effect(() => {
    q; libModel;
    clearTimeout(t);
    t = setTimeout(searchLib, q ? 300 : 0);
  });

  const capeUrl = (u: string) => u.replace(/^http:\/\//, "https://");
</script>

<div class="page">
  <div class="page-head">
    <div>
      <h1>Skins & capes</h1>
      <p class="muted">Change how you look in Minecraft. Changes are saved to your Microsoft/Minecraft account and show up everywhere.</p>
    </div>
  </div>

  {#if !app.accounts.length}
    <div class="empty">
      <div class="big">🧍</div>
      <h2>Add a Minecraft account first</h2>
      <p>Sign in with Microsoft in Prism, then come back here.</p>
      <button class="btn primary" onclick={() => api.openPrism().catch((e) => app.error(e))}><Icon name="plus" size={16} /> Add Microsoft account</button>
    </div>
  {:else}
    {#if app.accounts.length > 1}
      <div class="seg" style="margin-bottom:18px">
        {#each app.accounts as a (a.uuid)}<button class:on={a.uuid === uuid} onclick={() => (uuid = a.uuid ?? null)}>{a.name}</button>{/each}
      </div>
    {/if}

    {#if loadError}
      <div class="warn" in:fly={{ y: -8, duration: 300 }}>
        <Icon name="key" size={16} />
        <span style="flex:1">{loadError}</span>
        <button class="btn sm" onclick={loadProfile}><Icon name="refresh" size={14} /> Retry</button>
      </div>
    {/if}

    <div class="top">
      <section class="glass box current">
        <div class="row"><h2>{acc?.name ?? "…"}</h2><span class="spacer"></span>{#if pending}<span class="chip amber">Preview</span>{/if}</div>
        <div class="stage">
          {#if loading && !profile}
            <div class="skeleton" style="width:160px;height:320px"></div>
          {:else}
            {#key pending?.url ?? activeSkin?.url}
              <div in:fade={{ duration: 300 }}>
                <SkinView src={pending?.url ?? activeSkin?.url ?? acc?.skin_url} slim={pending ? model === "slim" : activeSkin?.variant === "SLIM"} scale={10} />
              </div>
            {/key}
          {/if}
        </div>
        <div class="row" style="justify-content:center;margin-bottom:12px">
          <div class="seg">
            <button class:on={model === "classic"} onclick={() => (model = "classic")}>Classic arms</button>
            <button class:on={model === "slim"} onclick={() => (model = "slim")}>Slim arms</button>
          </div>
        </div>
        <input type="file" accept="image/png" bind:this={fileInput} onchange={pickFile} hidden />
        {#if pending}
          <div class="row" style="justify-content:center">
            <button class="btn ghost" onclick={() => (pending = null)}>Cancel</button>
            <button class="btn primary" disabled={!!busy || !uuid} onclick={() => run("upload", () => api.skinUpload(uuid!, model, pending!.bytes), "New skin applied!")}>
              {#if busy === "upload"}<div class="spin"></div>{:else}<Icon name="check" size={16} />{/if} Apply this skin
            </button>
          </div>
        {:else}
          <div class="row" style="justify-content:center;flex-wrap:wrap">
            <button class="btn primary" disabled={!profile} onclick={() => fileInput?.click()}><Icon name="download" size={16} /> Upload skin…</button>
            {#if activeSkin && model !== (activeSkin.variant === "SLIM" ? "slim" : "classic")}
              <button class="btn" disabled={!!busy} onclick={() => run("model", () => api.skinUrl(uuid!, model, activeSkin.url.replace(/^http:/, "https:")), "Arm style updated")}>
                {#if busy === "model"}<div class="spin"></div>{/if} Use {model} arms
              </button>
            {/if}
            <button class="btn ghost" disabled={!profile || !!busy} onclick={() => run("reset", () => api.skinReset(uuid!), "Back to the default skin")}>
              {#if busy === "reset"}<div class="spin"></div>{:else}<Icon name="restart" size={15} />{/if} Reset
            </button>
          </div>
        {/if}
      </section>

      <section class="glass box">
        <div class="row"><h2>Capes</h2><span class="spacer"></span><span class="dim small">{profile ? `${profile.capes.length} owned` : ""}</span></div>
        {#if profile}
          <div class="capes">
            <button class="cape" class:on={!activeCape} disabled={!!busy} onclick={() => run("cape", () => api.cape(uuid!, null), "Cape hidden")}>
              <div class="nocape"><Icon name="x" size={22} /></div>
              <span>No cape</span>
            </button>
            {#each profile.capes as c (c.id)}
              <button class="cape" class:on={c.state === "ACTIVE"} disabled={!!busy} onclick={() => run("cape", () => api.cape(uuid!, c.id), `${c.alias} cape equipped`)}>
                <SkinView src={capeUrl(c.url)} cape scale={5} />
                <span class="clamp-1">{c.alias}</span>
              </button>
            {/each}
          </div>
          {#if !profile.capes.length}<p class="dim small" style="margin-top:10px">This account doesn't own any capes yet. Capes come from Minecraft events, Minecon and promotions.</p>{/if}
        {:else if loading}
          <div class="capes">{#each Array(3) as _}<div class="skeleton" style="height:120px"></div>{/each}</div>
        {:else}
          <p class="dim">Capes will show here once the account is connected.</p>
        {/if}
      </section>
    </div>

    <div class="section-title">
      <h2>Planet Nation Skin Library</h2>
      <span class="spacer"></span>
      <div class="search">
        <Icon name="search" size={15} />
        <input class="input" placeholder="Search skins" bind:value={q} />
      </div>
      <select class="input" bind:value={libModel} style="width:140px">
        <option value="">Any arms</option>
        <option value="classic">Classic</option>
        <option value="slim">Slim</option>
      </select>
    </div>
    <div class="libgrid">
      {#if lib === null}
        {#each Array(8) as _}<div class="skeleton" style="height:210px"></div>{/each}
      {:else}
        {#each lib as s, i (s.id)}
          <div class="lskin card hover" in:fly={{ y: 14, duration: 380, delay: (i % 24) * 25 }}>
            <img src={s.preview_url} alt={s.title} loading="lazy" />
            <div class="lmeta">
              <div class="clamp-1" style="font-weight:650">{s.title}</div>
              <div class="dim small clamp-1">{s.author ? `by ${s.author}` : ""} · {s.model}</div>
            </div>
            <button class="btn primary sm wear" disabled={!profile || !!busy} onclick={() => run(`lib:${s.id}`, () => api.skinUrl(uuid!, s.model, s.direct_url), `Now wearing ${s.title}`)}>
              {#if busy === `lib:${s.id}`}<div class="spin" style="width:14px;height:14px"></div>{/if} Wear
            </button>
          </div>
        {:else}
          <div class="dim" style="grid-column:1/-1;padding:20px">No skins found.</div>
        {/each}
      {/if}
    </div>
    {#if lib && libTotal > lib.length}<p class="dim small" style="text-align:center;margin-top:14px">Showing {lib.length} of {libTotal}. Search to narrow it down.</p>{/if}
  {/if}
</div>

<style>
  .warn { display: flex; align-items: center; gap: 10px; padding: 10px 12px 10px 14px; border-radius: 12px; margin-bottom: 16px; background: rgba(245, 185, 66, 0.1); border: 1px solid rgba(245, 185, 66, 0.3); color: #fbd98e; font-size: 13px; }
  .top { display: grid; grid-template-columns: minmax(300px, 380px) 1fr; gap: 16px; }
  .box { padding: 18px 20px; }
  .stage { display: grid; place-items: center; min-height: 350px; padding: 10px 0; background: radial-gradient(circle at 50% 60%, rgba(91, 140, 255, 0.18), transparent 60%); }
  .small { font-size: 12px; }
  .capes { display: grid; grid-template-columns: repeat(auto-fill, minmax(104px, 1fr)); gap: 10px; margin-top: 14px; }
  .cape { display: grid; justify-items: center; gap: 8px; padding: 12px 8px 10px; border-radius: 12px; border: 1px solid var(--border); background: var(--surface); color: var(--text-2); font: 600 12px var(--font); cursor: pointer; transition: all 0.2s var(--ease); min-width: 0; }
  .cape:hover:not(:disabled) { border-color: var(--border-strong); transform: translateY(-2px); color: var(--text); }
  .cape.on { border-color: rgba(91, 140, 255, 0.7); background: rgba(91, 140, 255, 0.12); color: var(--text); box-shadow: 0 6px 20px rgba(91, 140, 255, 0.25); }
  .cape span { max-width: 100%; }
  .nocape { width: 50px; height: 80px; border-radius: 6px; border: 2px dashed var(--border-strong); display: grid; place-items: center; color: var(--text-3); }
  .search { position: relative; width: 220px; }
  .search :global(svg) { position: absolute; left: 12px; top: 11px; color: var(--text-3); }
  .search input { padding-left: 34px; }
  .libgrid { display: grid; grid-template-columns: repeat(auto-fill, minmax(150px, 1fr)); gap: 12px; }
  .lskin { position: relative; overflow: hidden; display: flex; flex-direction: column; }
  .lskin img { width: 100%; height: 160px; object-fit: contain; background: radial-gradient(circle at 50% 70%, rgba(138, 91, 255, 0.2), transparent 65%); padding-top: 8px; transition: transform 0.4s var(--ease); }
  .lskin:hover img { transform: scale(1.06); }
  .lmeta { padding: 8px 12px 12px; }
  .wear { position: absolute; top: 8px; right: 8px; opacity: 0; transform: translateY(-4px); transition: all 0.25s var(--ease); }
  .lskin:hover .wear, .wear:focus-visible { opacity: 1; transform: none; }
  @media (max-width: 1100px) { .top { grid-template-columns: 1fr; } }
</style>
