<script lang="ts">
  // Front-facing 2D render of a Minecraft skin (classic or slim, 64×64 or legacy 64×32),
  // drawn from the skin texture itself so it's pixel-exact and needs no external renderer.
  let { src, slim = false, scale = 10, cape = false }: { src: string | null | undefined; slim?: boolean; scale?: number; cape?: boolean } = $props();
  let canvas: HTMLCanvasElement;
  let failed = $state(false);

  const https = (u: string) => u.replace(/^http:\/\/textures\.minecraft\.net/, "https://textures.minecraft.net");

  $effect(() => {
    const url = src, isSlim = slim, s = scale, isCape = cape;
    failed = false;
    const ctx = canvas.getContext("2d")!;
    ctx.imageSmoothingEnabled = false;
    if (!url) { ctx.clearRect(0, 0, canvas.width, canvas.height); return; }
    const img = new Image();
    img.crossOrigin = "anonymous";
    img.onerror = () => {
      // Retry without CORS (drawing still works, we never read pixels back).
      if (img.crossOrigin) { img.crossOrigin = null as any; img.src = https(url); } else failed = true;
    };
    img.onload = () => {
      ctx.clearRect(0, 0, canvas.width, canvas.height);
      ctx.imageSmoothingEnabled = false;
      const k = img.naturalWidth / 64; // HD skins
      const d = (sx: number, sy: number, w: number, h: number, dx: number, dy: number, flip = false) => {
        if (flip) {
          ctx.save();
          ctx.translate((dx + w) * s, dy * s);
          ctx.scale(-1, 1);
          ctx.drawImage(img, sx * k, sy * k, w * k, h * k, 0, 0, w * s, h * s);
          ctx.restore();
        } else ctx.drawImage(img, sx * k, sy * k, w * k, h * k, dx * s, dy * s, w * s, h * s);
      };
      if (isCape) { d(1, 1, 10, 16, 0, 0); return; }
      const legacy = img.naturalHeight / k < 64;
      const aw = isSlim ? 3 : 4;
      // base layer
      d(8, 8, 8, 8, 4, 0); // head
      d(20, 20, 8, 12, 4, 8); // body
      d(44, 20, aw, 12, 4 - aw, 8); // right arm (viewer's left)
      legacy ? d(44, 20, aw, 12, 12, 8, true) : d(36, 52, aw, 12, 12, 8); // left arm
      d(4, 20, 4, 12, 4, 20); // right leg
      legacy ? d(4, 20, 4, 12, 8, 20, true) : d(20, 52, 4, 12, 8, 20); // left leg
      // overlay layer
      d(40, 8, 8, 8, 4, 0); // hat
      if (!legacy) {
        d(20, 36, 8, 12, 4, 8);
        d(44, 36, aw, 12, 4 - aw, 8);
        d(52, 52, aw, 12, 12, 8);
        d(4, 36, 4, 12, 4, 20);
        d(4, 52, 4, 12, 8, 20);
      }
    };
    img.src = https(url);
  });
</script>

<div class="sv" class:cape>
  <canvas bind:this={canvas} width={(cape ? 10 : 16) * scale} height={(cape ? 16 : 32) * scale} class:hide={failed}></canvas>
  {#if failed}<div class="fail dim">Preview unavailable</div>{/if}
</div>

<style>
  .sv { display: grid; place-items: center; }
  canvas { image-rendering: pixelated; filter: drop-shadow(0 14px 24px rgba(0, 0, 0, 0.45)); }
  .sv:not(.cape) canvas { animation: idle 4s ease-in-out infinite; }
  @keyframes idle { 50% { transform: translateY(-5px); } }
  .hide { display: none; }
  .fail { font-size: 12px; padding: 20px; }
</style>
