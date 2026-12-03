<script lang="ts">
  // An instance's picture: the custom image if one is set, otherwise its coloured letter tile.
  import { fileUrl, type Instance } from "../lib/bridge";
  let { inst, size = 40, radius = 10, cover = false }: { inst: Instance; size?: number; radius?: number; cover?: boolean } = $props();
  let broken = $state(false);
  const src = $derived(!broken ? fileUrl(inst.icon_path) : null);
  const hue = $derived([...inst.name].reduce((a, c) => a + c.charCodeAt(0) * 31, 0) % 360);
  $effect(() => {
    inst.icon_path;
    broken = false;
  });
</script>

{#if cover}
  <div class="cover" style="--h:{hue}">
    {#if src}<img src={src} alt="" onerror={() => (broken = true)} />{:else}<span class="letter">{inst.name[0]?.toUpperCase()}</span>{/if}
  </div>
{:else}
  <div class="tile" style="--h:{hue};width:{size}px;height:{size}px;border-radius:{radius}px;font-size:{Math.round(size * 0.46)}px">
    {#if src}<img src={src} alt="" onerror={() => (broken = true)} />{:else}{inst.name[0]?.toUpperCase()}{/if}
  </div>
{/if}

<style>
  .tile { display: grid; place-items: center; flex: none; overflow: hidden; font-weight: 900; color: rgba(255, 255, 255, 0.92); background: linear-gradient(135deg, hsl(var(--h) 60% 40%), hsl(calc(var(--h) + 60) 60% 25%)); }
  .tile img, .cover img { width: 100%; height: 100%; object-fit: cover; }
  .cover { position: absolute; inset: 0; display: grid; place-items: center; background: radial-gradient(circle at 30% 20%, hsl(var(--h) 70% 50% / 0.9), transparent 60%), linear-gradient(135deg, hsl(var(--h) 55% 30%), hsl(calc(var(--h) + 60) 55% 18%)); }
  .cover img { position: absolute; inset: 0; transition: transform 0.5s var(--ease); }
  :global(.inst:hover) .cover img { transform: scale(1.06); }
  .letter { font-size: 42px; font-weight: 900; color: rgba(255, 255, 255, 0.9); text-shadow: 0 6px 20px rgba(0, 0, 0, 0.4); z-index: 1; transition: transform 0.4s var(--ease); }
  :global(.inst:hover) .letter { transform: scale(1.15) rotate(-6deg); }
</style>
