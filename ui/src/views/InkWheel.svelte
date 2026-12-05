<script lang="ts">
  // Mürekkep çarkı (Tercihler ▸ Arayüz ▸ Düzen: Mürekkep çarkı): sağ denetçi paneli yerine tuvalde sağ tıkla açılan daire.
  // İç halka: 8 eylem (tıklayınca uygulanır ve kapanır). Dış halka: 4 ayar, her biri − / + (tıkladıkça değişir, çark açık kalır).
  // Ortada üzerine gelinen dilimin adı ya da güncel ayarlar yazar. Esc, dışarı tıklama ya da yeniden sağ tık kapatır.
  import { WandSparkles, Layers, ScanText, Columns2, Paintbrush, Eraser, Lasso, SlidersHorizontal } from 'lucide-svelte';
  import { app } from '../lib/store.svelte';
  import { presetName } from '../lib/api';
  import { t } from '../lib/i18n/index.svelte';

  const R0 = 50, R1 = 128, R2 = 134, R3 = 166, SIZE = 2 * R3 + 8, C = SIZE / 2;
  const pos = $derived(app.wheel ? {
    x: Math.min(window.innerWidth - C - 6, Math.max(C + 6, app.wheel.x)),
    y: Math.min(window.innerHeight - C - 6, Math.max(C + 6, app.wheel.y)),
  } : { x: 0, y: 0 });

  const presets = $derived(app.settings?.presets ?? []);
  const curPreset = $derived(presets.find((p) => p.id === app.opts.preset_id));
  const blocked = $derived(!app.page || app.jobActive);
  function cyclePreset() {
    if (!presets.length) return;
    const i = presets.findIndex((p) => p.id === app.opts.preset_id);
    app.applyPreset(presets[(i + 1) % presets.length].id);
  }
  type Act = { label: string; icon: any; run: () => void; off?: boolean; on?: boolean; keep?: boolean };
  const acts = $derived<Act[]>([
    { label: t('wheel.clean'), icon: WandSparkles, run: () => app.run('clean', 'page'), off: blocked },
    { label: t('wheel.chapter'), icon: Layers, run: () => app.run('clean', 'chapter'), off: blocked },
    { label: t('wheel.refetch'), icon: ScanText, run: () => app.run('fetch', 'page'), off: blocked },
    { label: t('wheel.compare'), icon: Columns2, run: () => { app.compare = !app.compare; }, off: !app.hasClean, on: app.compare },
    { label: t('wheel.brush'), icon: Paintbrush, run: () => { app.tool = 'brush'; }, on: app.tool === 'brush' },
    { label: t('wheel.eraser'), icon: Eraser, run: () => { app.tool = 'eraser'; }, on: app.tool === 'eraser' },
    { label: t('wheel.lasso'), icon: Lasso, run: () => { app.tool = 'lasso'; }, on: app.tool === 'lasso' },
    { label: curPreset ? presetName(curPreset).split(/[–-]/)[0].trim() : t('wheel.mode'), icon: SlidersHorizontal, run: cyclePreset, keep: true },
  ]);
  function custom() { app.opts.preset_id = 'custom'; app.saveOpts(); }
  type Knob = { label: string; value: string; step: (d: number) => void };
  const knobs = $derived<Knob[]>([
    { label: t('wheel.dilate'), value: `${app.opts.dilation}px`, step: (d) => { app.opts.dilation = Math.max(0, Math.min(16, app.opts.dilation + d)); custom(); } },
    { label: t('wheel.feather'), value: `${app.opts.feather}px`, step: (d) => { app.opts.feather = Math.max(0, Math.min(16, app.opts.feather + d)); custom(); } },
    { label: t('wheel.conf'), value: app.opts.confidence.toFixed(2), step: (d) => { app.opts.confidence = Math.round(Math.max(0.05, Math.min(0.95, app.opts.confidence + d * 0.05)) * 100) / 100; custom(); } },
    { label: t('wheel.size'), value: `${app.brushSize}px`, step: (d) => { app.brushSize = Math.max(2, Math.min(400, Math.round(app.brushSize * (d > 0 ? 1.25 : 0.8)))); } },
  ]);

  let hover = $state<string | null>(null);
  const rad = (a: number) => (a * Math.PI) / 180;
  const pt = (r: number, a: number) => [C + r * Math.cos(rad(a)), C + r * Math.sin(rad(a))];
  function sector(r0: number, r1: number, a0: number, a1: number) {
    const [x0, y0] = pt(r1, a0), [x1, y1] = pt(r1, a1), [x2, y2] = pt(r0, a1), [x3, y3] = pt(r0, a0);
    const big = a1 - a0 > 180 ? 1 : 0;
    return `M${x0},${y0} A${r1},${r1} 0 ${big} 1 ${x1},${y1} L${x2},${y2} A${r0},${r0} 0 ${big} 0 ${x3},${y3} Z`;
  }
  // iç dilim i: tepeden başlar, saat yönünde
  const a0 = (i: number) => -90 - 22.5 + i * 45;
  function close() { app.wheel = null; hover = null; }
  // Windows'ta sağ tuş bırakılınca "contextmenu" olayı çark açıldıktan hemen sonra gelir; o olay çarkı kapatmasın
  let openedAt = 0;
  $effect(() => { if (app.wheel) openedAt = performance.now(); });
  function onCtx(e: MouseEvent) { e.preventDefault(); if (performance.now() - openedAt > 350) close(); }
  function act(a: Act) { if (a.off) return; a.run(); if (!a.keep) close(); }
  function onKey(e: KeyboardEvent) { if (app.wheel && e.key === 'Escape') { e.stopPropagation(); close(); } }
</script>

<svelte:window onkeydown={onKey} />

{#if app.wheel}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="fixed inset-0 z-[90]" onpointerdown={(e) => { if (e.target === e.currentTarget) close(); }} oncontextmenu={onCtx}>
    <div class="wheel absolute" style="left:{pos.x - C}px; top:{pos.y - C}px; width:{SIZE}px; height:{SIZE}px">
      <svg width={SIZE} height={SIZE} class="absolute inset-0 overflow-visible">
        <!-- iç halka: eylemler -->
        {#each acts as a, i}
          <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
          <path d={sector(R0, R1, a0(i) + 1, a0(i) + 44)}
            class="slice {a.off ? 'off' : ''} {a.on ? 'on' : ''} {hover === 'a' + i ? 'hot' : ''}"
            onpointerenter={() => (hover = 'a' + i)} onpointerleave={() => (hover = null)} onclick={() => act(a)} />
        {/each}
        <!-- dış halka: ayarlar (−/+) -->
        {#each knobs as k, i}
          {#each [-1, 1] as d, j}
            {@const s0 = -90 - 45 + i * 90 + j * 45}
            <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
            <path d={sector(R2, R3, s0 + 1.5, s0 + 43.5)} class="knob {hover === `k${i}${j}` ? 'hot' : ''}"
              onpointerenter={() => (hover = `k${i}${j}`)} onpointerleave={() => (hover = null)} onclick={() => k.step(d)} />
          {/each}
        {/each}
        <circle cx={C} cy={C} r={R0 - 4} class="hub" />
      </svg>
      <!-- etiketler (HTML: simgeler) -->
      {#each acts as a, i}
        {@const [x, y] = pt((R0 + R1) / 2 + 2, a0(i) + 22.5)}
        {@const Icon = a.icon}
        <span class="lbl {a.off ? 'opacity-35' : ''} {a.on || hover === 'a' + i ? 'text-paper' : ''}" style="left:{x}px; top:{y}px">
          <Icon size={19} strokeWidth={2.25} />
        </span>
      {/each}
      {#each knobs as k, i}
        {#each [-1, 1] as d, j}
          {@const [x, y] = pt((R2 + R3) / 2, -90 - 45 + i * 90 + j * 45 + 22.5)}
          <span class="kl {hover === `k${i}${j}` ? 'text-paper' : ''}" style="left:{x}px; top:{y}px">{d < 0 ? '−' : '+'}</span>
        {/each}
      {/each}
      <div class="hubtxt" style="left:{C}px; top:{C}px">
        {#if hover?.startsWith('a')}
          {@const a = acts[+hover.slice(1)]}
          <span class="disp text-[15px] leading-[1.05]">{a.label}</span>
        {:else if hover?.startsWith('k')}
          {@const k = knobs[+hover[1]]}
          <span class="eyebrow !text-[9px]">{k.label}</span><span class="mono font-semibold text-[15px]">{k.value}</span>
        {:else}
          <span class="eyebrow !text-[9px]">{t('wheel.title')}</span>
          <span class="mono text-[10px] leading-[1.35]">{app.opts.dilation}px · {app.opts.confidence.toFixed(2)}</span>
        {/if}
      </div>
    </div>
  </div>
{/if}

<style>
  .wheel { animation: wheelin 140ms cubic-bezier(.2, .9, .3, 1.2) both; filter: drop-shadow(5px 5px 0 var(--color-ink)); }
  @keyframes wheelin { from { transform: scale(.7) rotate(-20deg); opacity: 0; } }
  .slice { fill: var(--color-sheet); stroke: var(--color-ink); stroke-width: 2.5; cursor: pointer; transition: fill 80ms; }
  .slice.on { fill: var(--color-ink); }
  .slice.hot { fill: var(--color-red); }
  .slice.off { cursor: default; fill: #e9e4d8; }
  .slice.off.hot { fill: #e9e4d8; }
  .knob { fill: var(--color-paper); stroke: var(--color-ink); stroke-width: 2; cursor: pointer; }
  .knob.hot { fill: var(--color-ink); }
  .hub { fill: var(--color-sheet); stroke: var(--color-ink); stroke-width: 2.5; }
  .lbl, .kl, .hubtxt { position: absolute; transform: translate(-50%, -50%); pointer-events: none; }
  .lbl { display: grid; place-items: center; }
  .kl { font: 700 15px/1 var(--font-mono); }
  .hubtxt { width: 84px; text-align: center; display: flex; flex-direction: column; align-items: center; gap: 2px; text-transform: uppercase; }
</style>
