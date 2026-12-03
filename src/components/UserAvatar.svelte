<script lang="ts">
  // The Planet Nation account picture (OIDC "picture" claim), else the game panel avatar, else the
  // first letter of the username. Minecraft heads are only used for Minecraft accounts.
  import { app } from "../lib/app.svelte";
  import { api } from "../lib/bridge";
  let { size = 34, radius = 10 }: { size?: number; radius?: number } = $props();
  let broken = $state(false);
  let panelPic = $state<string | null>(null);
  $effect(() => {
    api.panelStatus().then((p) => {
      const u = (p.account as any)?.avatar_url;
      panelPic = typeof u === "string" && /^https:\/\//.test(u) ? u : null;
    }).catch(() => {});
  });
  const pn = $derived(app.user?.picture && /^https:\/\//.test(app.user.picture) ? app.user.picture : null);
  const pic = $derived(broken ? null : (pn ?? panelPic));
  const letter = $derived((app.user?.preferred_username ?? "?").slice(0, 1).toUpperCase());
</script>

<div class="ua" style="width:{size}px;height:{size}px;border-radius:{radius}px;font-size:{Math.round(size * 0.45)}px">
  {#if pic}<img src={pic} alt="" onerror={() => (broken = true)} />{:else}{letter}{/if}
</div>

<style>
  .ua { display: grid; place-items: center; flex: none; overflow: hidden; background: var(--grad); color: white; font-weight: 800; }
  .ua img { width: 100%; height: 100%; object-fit: cover; }
</style>
