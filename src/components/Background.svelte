<script lang="ts">
  import { onMount } from "svelte";
  let canvas: HTMLCanvasElement;

  // Slow drifting starfield with a few twinkles — cheap (one canvas, ~140 points).
  onMount(() => {
    const ctx = canvas.getContext("2d")!;
    let w = 0, h = 0, raf = 0;
    const reduce = matchMedia("(prefers-reduced-motion: reduce)").matches;
    const stars = Array.from({ length: 140 }, () => ({
      x: Math.random(), y: Math.random(), z: Math.random() * 0.8 + 0.2, t: Math.random() * Math.PI * 2,
    }));
    const resize = () => {
      const dpr = devicePixelRatio || 1;
      w = canvas.clientWidth; h = canvas.clientHeight;
      canvas.width = w * dpr; canvas.height = h * dpr;
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    };
    resize();
    addEventListener("resize", resize);
    const tick = () => {
      ctx.clearRect(0, 0, w, h);
      for (const s of stars) {
        if (!reduce) { s.x -= 0.00004 * s.z; s.t += 0.02 * s.z; }
        if (s.x < 0) s.x += 1;
        const a = 0.25 + 0.35 * s.z + 0.2 * Math.sin(s.t);
        ctx.fillStyle = `rgba(200,215,255,${a})`;
        ctx.beginPath();
        ctx.arc(s.x * w, s.y * h, s.z * 1.3, 0, Math.PI * 2);
        ctx.fill();
      }
      raf = requestAnimationFrame(tick);
    };
    tick();
    return () => { cancelAnimationFrame(raf); removeEventListener("resize", resize); };
  });
</script>

<div class="bg" aria-hidden="true">
  <div class="blob b1"></div>
  <div class="blob b2"></div>
  <div class="blob b3"></div>
  <canvas bind:this={canvas}></canvas>
  <div class="grain"></div>
</div>

<style>
  .bg { position: fixed; inset: 0; z-index: 0; overflow: hidden; background: radial-gradient(1200px 700px at 70% -10%, #131b3a 0%, transparent 60%), var(--bg); pointer-events: none; }
  canvas { position: absolute; inset: 0; width: 100%; height: 100%; }
  .blob { position: absolute; border-radius: 50%; filter: blur(90px); opacity: 0.32; will-change: transform; }
  .b1 { width: 620px; height: 620px; background: #5b8cff; top: -220px; right: -120px; animation: drift1 26s ease-in-out infinite alternate; }
  .b2 { width: 520px; height: 520px; background: #8a5bff; bottom: -240px; left: 120px; animation: drift2 32s ease-in-out infinite alternate; opacity: 0.26; }
  .b3 { width: 380px; height: 380px; background: #3ddc97; top: 40%; right: 18%; animation: drift3 38s ease-in-out infinite alternate; opacity: 0.12; }
  @keyframes drift1 { to { transform: translate(-180px, 120px) scale(1.15); } }
  @keyframes drift2 { to { transform: translate(220px, -140px) scale(0.9); } }
  @keyframes drift3 { to { transform: translate(-260px, 80px) scale(1.25); } }
  .grain { position: absolute; inset: 0; opacity: 0.05; background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='160' height='160'%3E%3Cfilter id='n'%3E%3CfeTurbulence type='fractalNoise' baseFrequency='.9' numOctaves='2'/%3E%3C/filter%3E%3Crect width='100%25' height='100%25' filter='url(%23n)'/%3E%3C/svg%3E"); }
</style>
