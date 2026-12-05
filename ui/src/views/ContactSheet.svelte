<script lang="ts">
  // Kontakt baskı: bölüm boyu temizlikte masanın yerine bütün sayfalar siyah bir film tabakasında dizilir.
  // İşlenen sayfa küçük resminde canlı silinir (arka ucun bölge parçaları), biten sayfaya TEMİZ mührü, hatalıya ret damgası iner.
  // Bir kareye tıklayınca o sayfaya uçulur (masa ↔ kütüphane geçişiyle aynı: lib/morph.ts); Esc masaya döner, iş sürer.
  import { ArrowLeft } from 'lucide-svelte';
  import { thumbUrl, cleanThumbUrl, type Page } from '../lib/api';
  import { app } from '../lib/store.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import { morph } from '../lib/morph';
  import Stamp from '../ui/Stamp.svelte';

  const pad = (n: number) => String(n).padStart(2, '0');
  const st = (p: Page) => app.pageStatus[p.id]?.status ?? p.status;
  const rev = (p: Page) => app.pageStatus[p.id]?.rev ?? p.rev;
  const curId = $derived(app.jobActive ? app.job?.current ?? null : null);
  const cleanedN = $derived(app.pages.filter((p) => st(p) === 'cleaned').length);
  const errN = $derived(app.pages.filter((p) => st(p) === 'error').length);

  async function fly(i: number, el: HTMLElement) {
    await app.cv?.flush();
    el.style.setProperty('view-transition-name', 'desk-view');
    morph(() => { el.style.removeProperty('view-transition-name'); app.sheet = false; app.index = i; });
  }
  function close() { morph(() => { app.sheet = false; }); }
  function onKey(e: KeyboardEvent) { if (e.key === 'Escape' && !app.dialog && !app.help) { e.stopPropagation(); close(); } }

  // işlenen sayfanın küçük resmine gelen bölge parçaları çizilir
  function liveThumb(cv: HTMLCanvasElement, p: Page) {
    const x = cv.getContext('2d')!;
    let base: HTMLImageElement | null = null, pending: any[] = [];
    const img = new Image();
    img.onload = () => {
      base = img; cv.width = img.naturalWidth; cv.height = img.naturalHeight; x.drawImage(img, 0, 0);
      for (const e of pending) paint(e); pending = [];
    };
    img.src = thumbUrl(p.id, rev(p));
    function paint(e: any) {
      const pi = new Image();
      pi.onload = () => {
        const k = cv.width / p.width, [rx, ry, rw, rh] = e.rect;
        x.drawImage(pi, rx * k, ry * k, rw * k, rh * k);
      };
      pi.src = e.png;
    }
    const sub = (e: any) => { if (e.type === 'region' && e.page_id === p.id) { if (base) paint(e); else pending.push(e); } };
    app.liveSubs.add(sub);
    return { destroy() { app.liveSubs.delete(sub); } };
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="sheet absolute inset-0 z-30 overflow-y-auto fade-in">
  <div class="sticky top-0 z-10 flex items-center gap-4 px-6 h-[64px] bg-ink border-b-[2.5px] border-paper/20">
    <span class="disp text-[26px] leading-none text-paper">{t('sheet.title')}</span>
    <span class="mono text-[12px] text-paper/70 truncate">{app.project?.name ?? ''} · {t('sheet.count', { n: cleanedN, total: app.pages.length })}{#if errN} · <span class="text-red">{t('sheet.errors', { n: errN })}</span>{/if}</span>
    {#if !app.jobActive && app.job?.mode === 'clean'}<span class="tag tag-red !bg-red !text-paper !border-red">{t('sheet.done')}</span>{/if}
    <div class="flex-1"></div>
    <button class="btn print !h-[42px] !px-4 !gap-2.5 !shadow-[4px_4px_0_var(--color-red)]" onclick={close}>
      <ArrowLeft size={16} strokeWidth={2.5} /><span class="disp text-[18px] leading-none font-normal">{t('home.back_desk')}</span><span class="kbd opacity-70">ESC</span>
    </button>
  </div>
  <div class="px-7 pt-6 pb-12 grid gap-x-6 gap-y-8" style="grid-template-columns:repeat(auto-fill, minmax(150px, 1fr))">
    {#each app.pages as p, i (p.id)}
      {@const s = st(p)}
      {@const live = curId === p.id}
      {@const lp = app.pageLive[p.id]}
      <button class="frame group text-left" onclick={(e) => fly(i, (e.currentTarget as HTMLElement).querySelector('.print-img') as HTMLElement)} title={app.pageStatus[p.id]?.error || p.error || ''}>
        <span class="print-img relative block bg-white border-[2.5px] {live ? 'border-red is-live' : 'border-paper'} overflow-hidden {s === 'cleaned' || live ? '' : 'opacity-45'} group-hover:opacity-100 transition-opacity"
          style="aspect-ratio:{p.width}/{p.height}">
          {#if live}
            <canvas class="absolute inset-0 w-full h-full" use:liveThumb={p}></canvas>
          {:else if s === 'cleaned'}
            <img src={cleanThumbUrl(p.id, rev(p))} alt="" class="absolute inset-0 w-full h-full object-cover" draggable="false" />
          {:else}
            <img src={thumbUrl(p.id, rev(p))} alt="" class="absolute inset-0 w-full h-full object-cover" draggable="false" />
          {/if}
          {#if s === 'cleaned'}<span class="absolute -right-1 top-1"><Stamp size={58} /></span>{/if}
          {#if s === 'error'}<span class="absolute left-2 top-3"><Stamp kind="error" size={56} /></span>{/if}
        </span>
        <span class="mt-2 flex items-center gap-2 mono text-[11.5px] text-paper">
          <span class="font-semibold {live ? 'bg-red px-1' : ''}">P.{pad(i + 1)}</span>
          {#if live && lp}
            <span class="flex-1 h-[7px] border border-paper/60 relative"><span class="absolute inset-y-0 left-0 bg-paper transition-[width] duration-300" style="width:{(lp.done / Math.max(1, lp.total)) * 100}%"></span></span>
            <span class="text-paper/70">{lp.done}/{lp.total}</span>
          {:else if live}
            <span class="text-paper/70">{t('sheet.working')}</span>
          {/if}
        </span>
      </button>
    {/each}
  </div>
</div>

<style>
  /* film tabakası: siyah zemin, koyu ince tram */
  .sheet {
    background-color: var(--color-ink);
    background-image: radial-gradient(circle at 50% 50%, #2a2a2a 0 3px, transparent 3.5px);
    background-size: 22px 22px;
    background-position: 8px 72px;
  }
  .print-img { box-shadow: 5px 5px 0 #000; }
  .is-live { animation: livepulse 1.1s ease-in-out infinite; }
  @keyframes livepulse { 50% { box-shadow: 5px 5px 0 #000, 0 0 0 4px rgba(225, 52, 30, .45); } }
</style>
