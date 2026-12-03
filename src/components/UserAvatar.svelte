<script lang="ts">
  // Planet Nation profile picture (OIDC "picture" claim) → Minecraft head of the chosen account → initial.
  import { app } from "../lib/app.svelte";
  import { avatar } from "../lib/pn";
  let { size = 34, radius = 10 }: { size?: number; radius?: number } = $props();
  let broken = $state(false);
  const pic = $derived(!broken && app.user?.picture && /^https:\/\//.test(app.user.picture) ? app.user.picture : null);
  const head = $derived(!pic && app.account ? avatar(app.account.name, "head3d", size * 2) : null);
  const letter = $derived((app.user?.preferred_username ?? "?").slice(0, 1).toUpperCase());
</script>

<div class="ua" style="width:{size}px;height:{size}px;border-radius:{radius}px;font-size:{Math.round(size * 0.45)}px">
  {#if pic}
    <img src={pic} alt="" onerror={() => (broken = true)} />
  {:else if head}
    <img src={head} alt="" class="head" />
  {:else}
    {letter}
  {/if}
</div>

<style>
  .ua { display: grid; place-items: center; flex: none; overflow: hidden; background: var(--grad); color: white; font-weight: 800; }
  .ua img { width: 100%; height: 100%; object-fit: cover; }
  .ua img.head { width: 82%; height: 82%; object-fit: contain; image-rendering: pixelated; filter: drop-shadow(0 2px 4px rgba(0, 0, 0, 0.35)); }
</style>
