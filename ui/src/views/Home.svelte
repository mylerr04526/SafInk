<script lang="ts">
  import { ArrowLeft, FolderOpen, Images, Plus, Trash2, Settings, Boxes, FolderInput, ArrowRight, Pencil, Download } from 'lucide-svelte';
  import { api, thumbUrl, type Manga, type Chapter } from '../lib/api';
  import { app } from '../lib/store.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import { importChapterFolder, quickFromPicker } from '../lib/actions';
  import Logo from '../ui/Logo.svelte';
  import Stamp from '../ui/Stamp.svelte';

  interface Card { ch: Chapter; manga: string; thumb: number | null }
  let mangas = $state<Manga[]>([]);
  let sel = $state<number | 'recent'>('recent');
  let cards = $state<Card[]>([]);
  let newName = $state('');
  let adding = $state(false);
  let renId = $state<number | null>(null);
  let renDraft = $state('');
  // kaldığın yerden devam: son açılan bölüm/sayfa hâlâ varsa en üstte gösterilir
  let resume = $state<{ pageId: number; index: number; total: number } | null>(null);
  async function loadResume() {
    const l = app.last;
    resume = null;
    if (!l) return;
    try {
      const pages = await api.listPages(l.chapterId);
      if (!pages.length) { app.forgetLast(); return; }
      const i = pages.findIndex((p) => p.id === l.pageId);
      const idx = i >= 0 ? i : Math.min(l.index, pages.length - 1);
      resume = { pageId: pages[idx].id, index: idx, total: pages.length };
    } catch { resume = null; }
  }
  $effect(() => { app.last; app.tick; loadResume(); });
  const noModel = $derived(app.models.length > 0 && !app.models.some((m) => m.installed));
  async function commitRename(c: Card) {
    if (renId !== c.ch.id) return;
    renId = null;
    const n = renDraft.trim();
    if (n && n !== c.ch.name && (await app.renameChapter(c.ch.id, n))) { c.ch.name = n; if (app.project?.chapterId === c.ch.id) app.project.name = n; }
  }

  async function loadMangas() { mangas = (await api.listManga()).filter((m) => m.name !== '__quick__'); }
  async function loadCards() {
    let list: { ch: Chapter; manga: string }[] = [];
    if (sel === 'recent') {
      for (const m of mangas) for (const c of await api.listChapters(m.id)) list.push({ ch: c, manga: m.name });
      list.sort((a, b) => b.ch.id - a.ch.id); list = list.slice(0, 12);
    } else {
      const m = mangas.find((x) => x.id === sel);
      if (m) list = (await api.listChapters(m.id)).map((c) => ({ ch: c, manga: m.name }));
    }
    const next: Card[] = list.map((x) => ({ ...x, thumb: null }));
    cards = next;
    next.forEach((c, i) => api.listPages(c.ch.id).then((p) => { if (cards[i]) cards[i].thumb = p[0]?.id ?? null; }));
  }
  $effect(() => { app.tick; loadMangas(); });
  $effect(() => { sel; mangas; loadCards(); });

  async function addManga() {
    if (!newName.trim()) return;
    const id = await api.createManga(newName.trim());
    newName = ''; adding = false; await loadMangas(); sel = id;
  }
  async function delChapter(c: Card, e: Event) {
    e.stopPropagation();
    if (!(await app.ask(t('home.ask_remove_chapter', { name: c.ch.name })))) return;
    if (app.project?.chapterId === c.ch.id) { app.project = null; app.pages = []; }
    await api.deleteChapter(c.ch.id); await loadMangas(); await loadCards();
  }
  async function delManga(m: Manga) {
    if (!(await app.ask(t('home.ask_remove_manga', { name: m.name })))) return;
    await api.deleteManga(m.id); if (sel === m.id) sel = 'recent'; await loadMangas();
  }
  const curManga = $derived(typeof sel === 'number' ? mangas.find((m) => m.id === sel) : undefined);
  function close() { app.closeHome(); }
  // "masada" kartı: kütüphaneye geçerken masa bu çerçeveye küçülür; kart görünmezken sağ altta dönüş rozeti çıkar
  const HERO_H = 250;
  const shotAspect = $derived(app.deskShot ? app.deskShot.w / Math.max(1, app.deskShot.h) : 1.4);
  const heroW = $derived(Math.round(Math.min(Math.max(HERO_H * shotAspect, 180), 460)));
  const cleanedNow = $derived(app.pages.filter((p) => p.status === 'cleaned').length);
  let heroVisible = $state(true);
  function watchHero(el: HTMLElement) {
    const io = new IntersectionObserver(([e]) => (heroVisible = e.isIntersecting), { threshold: 0.15 });
    io.observe(el);
    return { destroy() { io.disconnect(); heroVisible = true; } };
  }
  const pad = (n: number) => String(n).padStart(2, '0');
</script>

<svelte:window onkeydown={(e) => e.key === 'Escape' && close()} />

<div class="fixed inset-0 z-[75] bg-paper p-[10px] grid gap-[10px] {app.project ? '' : 'fade-in'}" style="grid-template-columns:250px minmax(0,1fr); grid-template-rows:minmax(0,1fr)">
  <!-- kütüphane rafı -->
  <aside class="koma flex flex-col overflow-hidden">
    <div class="h-[64px] shrink-0 bg-ink text-paper flex items-center px-4" data-tauri-drag-region><Logo size={30} /></div>
    <button class="h-[44px] shrink-0 px-3.5 flex items-center gap-2 border-y-[2.5px] border-ink text-left {sel === 'recent' ? 'bg-ink text-paper' : 'hover:bg-desk'}" onclick={() => (sel = 'recent')}>
      <span class="disp text-[18px] leading-none">{t('home.desk')}</span><span class="mono text-[11px] opacity-60 ml-auto">{t('home.desk_sub')}</span>
    </button>
    <div class="h-[40px] shrink-0 px-3.5 flex items-center tone-light border-b-[1.5px] border-ink">
      <span class="disp text-[17px] leading-none bg-sheet px-1.5 py-1 -ml-1.5">{t('home.shelf')}</span>
      <span class="mono text-[11px] bg-sheet px-1 ml-2">{pad(mangas.length)}</span>
      <div class="flex-1"></div>
      <button class="btn btn-sm btn-icon !h-6 !w-6" data-tip={t('home.new_manga')} aria-label={t('home.new_manga')} onclick={() => (adding = !adding)}><Plus size={14} strokeWidth={2.5} /></button>
    </div>
    {#if adding}
      <div class="p-2.5 border-b-[1.5px] border-ink slidein">
        <!-- svelte-ignore a11y_autofocus -->
        <input class="field" placeholder={t('home.manga_name_ph')} bind:value={newName} autofocus onkeydown={(e) => { if (e.key === 'Enter') addManga(); if (e.key === 'Escape') { adding = false; e.stopPropagation(); } }} />
      </div>
    {/if}
    <div class="flex-1 min-h-0 overflow-y-auto">
      {#each mangas as m (m.id)}
        <div class="group flex items-stretch border-b-[1.5px] border-ink/15 {sel === m.id ? 'bg-ink text-paper' : 'hover:bg-desk'}">
          <button class="flex-1 min-w-0 py-2.5 pl-3.5 pr-2 text-left" onclick={() => (sel = m.id)}>
            <div class="font-semibold truncate leading-tight">{m.name}</div>
            <div class="mono text-[10.5px] opacity-60 mt-0.5">{t('home.chapters_n', { n: pad(m.chapters) })}</div>
          </button>
          <button class="hidden group-hover:grid place-items-center w-9 hover:text-red" aria-label={t('common.remove')} data-tip={t('home.remove_shelf')} onclick={() => delManga(m)}><Trash2 size={14} /></button>
        </div>
      {/each}
      {#if !mangas.length}<div class="text-[12.5px] muted p-3.5 leading-5">{t('home.shelf_empty')}</div>{/if}
    </div>
    <div class="shrink-0 border-t-[2.5px] border-ink grid grid-cols-2">
      <button class="h-[44px] flex items-center justify-center gap-2 font-semibold border-r-[1.5px] border-ink hover:bg-ink hover:text-paper" onclick={() => { app.prefsTab = 'models'; app.dialog = 'prefs'; }}><Boxes size={15} /> {t('common.models')}</button>
      <button class="relative h-[44px] flex items-center justify-center gap-2 font-semibold hover:bg-ink hover:text-paper" onclick={() => { app.prefsTab = 'clean'; app.dialog = 'prefs'; }}><Settings size={15} /> {t('prefs.title')}</button>
    </div>
    {#if app.hw?.gpu_name}
      <div class="shrink-0 border-t-[1.5px] border-ink px-3.5 py-2 mono text-[10.5px] leading-4 bg-paper">
        <div class="truncate font-semibold">{app.hw.gpu_name}</div>
        <div class="muted">{app.hw.vram_gb.toFixed(0)} GB VRAM · {app.hw.ram_gb.toFixed(0)} GB RAM</div>
      </div>
    {/if}
  </aside>

  <!-- içerik -->
  <main class="koma overflow-y-auto bg-desk">
    <div class="max-w-[1120px] px-8 pt-7 pb-12">
      {#if app.project}
        <!-- masada: açık bölüm kütüphanede en önde; masa buraya küçülerek iner, tıklayınca buradan büyür -->
        <section class="koma mb-[22px] flex items-stretch shadow-[6px_6px_0_var(--color-ink)]" use:watchHero>
          <button class="deskmat relative shrink-0 border-r-[2.5px] border-ink overflow-hidden bg-desk cursor-zoom-in"
            style="height:{HERO_H}px; width:{heroW}px; view-transition-name:desk-view"
            aria-label={t('home.back_desk')} onclick={close}>
            {#if app.deskShot}<img src={app.deskShot.url} alt="" class="absolute inset-0 w-full h-full object-cover" draggable="false" />
            {:else if app.page}<img src={thumbUrl(app.page.id, app.page.rev)} alt="" class="absolute inset-y-[8%] left-1/2 -translate-x-1/2 h-[84%] bg-white border-[1.5px] border-ink" draggable="false" />{/if}
          </button>
          <div class="flex-1 min-w-0 px-6 py-5 flex flex-col relative">
            <span class="absolute right-5 top-4"><Stamp size={72} text={t('home.on_desk_stamp')} /></span>
            <span class="eyebrow">{t('home.on_desk')}</span>
            <span class="disp text-[34px] leading-none mt-2.5 truncate pr-20">{app.project.manga}</span>
            <span class="mono text-[12.5px] mt-2 truncate pr-20">{app.project.quick ? '' : app.project.name + ' · '}P.{pad(app.index + 1)} / {pad(app.pages.length)}</span>
            <div class="mt-3.5 flex items-center gap-2.5">
              <span class="w-48 h-[11px] border-[1.5px] border-ink bg-sheet relative"><span class="absolute inset-y-0 left-0 {cleanedNow === app.pages.length && cleanedNow ? 'bg-ink' : 'tone'}" style="width:{app.pages.length ? (cleanedNow / app.pages.length) * 100 : 0}%"></span></span>
              <span class="mono text-[11.5px] font-semibold">{t('home.on_desk_clean', { n: cleanedNow, total: app.pages.length })}</span>
            </div>
            <div class="flex-1 min-h-4"></div>
            <button class="btn print btn-ink !h-[50px] !px-5 self-start !gap-3 group" onclick={close}>
              <ArrowLeft size={18} strokeWidth={2.5} class="transition-transform group-hover:-translate-x-1" />
              <span class="disp text-[21px] leading-none font-normal">{t('home.back_page', { n: pad(app.index + 1) })}</span>
              <span class="kbd opacity-70">ESC</span>
            </button>
          </div>
        </section>
      {/if}
      {#if resume && app.last && sel === 'recent' && !app.project}
        <!-- kaldığın yerden devam: tek tıkla son bölüm ve sayfa -->
        <button class="koma w-full mb-[18px] flex items-stretch text-left group hover:bg-ink hover:text-paper transition-colors" onclick={() => app.resume()}>
          <span class="w-[64px] shrink-0 border-r-[2.5px] border-ink bg-white overflow-hidden"><img src={thumbUrl(resume.pageId, 1)} alt="" class="w-full h-full object-cover object-top" draggable="false" /></span>
          <span class="flex-1 min-w-0 px-4 py-3 flex flex-col justify-center">
            <span class="eyebrow group-hover:!text-paper/70">{t('home.resume')}</span>
            <span class="disp text-[22px] leading-none mt-1.5 truncate">{app.last.manga}</span>
            <span class="mono text-[12px] mt-1.5 truncate">{app.last.name} · P.{pad(resume.index + 1)} / {pad(resume.total)}</span>
          </span>
          <span class="shrink-0 flex items-center gap-2 pr-5 font-semibold">{t('home.resume_btn')} <ArrowRight size={16} class="transition-transform group-hover:translate-x-1" /></span>
        </button>
      {/if}
      {#if noModel}
        <div class="koma !border-red mb-[18px] flex items-center gap-4 pl-5 pr-3 h-[68px] shadow-[5px_5px_0_var(--color-red)]">
          <span class="tag tag-red">{t('home.first_step')}</span>
          <span class="font-semibold text-[14px]">{t('home.need_model')}</span>
          <div class="flex-1"></div>
          <button class="btn print btn-ink" onclick={() => { app.prefsTab = 'models'; app.dialog = 'prefs'; }}><Download size={15} strokeWidth={2.5} /> {t('home.get_model')}</button>
        </div>
      {/if}
      {#if sel === 'recent'}
        <!-- iki giriş karesi: manga sayfasındaki iki koma gibi -->
        <div class="grid grid-cols-[1.4fr_1fr] gap-[10px] mb-9">
          <div class="koma p-5 {app.dragging ? '!border-dashed' : ''}">
            <div class="absolute inset-y-0 right-0 w-[38%] tone-light border-l-[1.5px] border-ink"></div>
            <div class="relative">
              <div class="disp text-[34px] leading-[0.95]">{t('home.quick_1')}<br />{t('home.quick_2')}</div>
              <p class="mt-3 max-w-[300px] leading-5">{t('home.quick_desc')}</p>
              <div class="flex gap-3 mt-5">
                <button class="btn print btn-ink" onclick={() => quickFromPicker('files')}><Images size={16} /> {t('home.pick_pages')}</button>
                <button class="btn print" onclick={() => quickFromPicker('folder')}><FolderOpen size={16} /> {t('home.pick_folder')}</button>
              </div>
            </div>
            <div class="absolute right-6 top-1/2 -translate-y-1/2 disp text-[15px] bg-sheet border-[2.5px] border-ink px-3 py-2 rotate-[4deg] shadow-[4px_4px_0_var(--color-ink)]">{t('home.drag_drop')}</div>
          </div>
          <button class="koma p-5 text-left flex flex-col group hover:bg-ink hover:text-paper transition-colors" onclick={() => importChapterFolder()}>
            <FolderInput size={26} strokeWidth={2} />
            <div class="disp text-[34px] leading-[0.95] mt-3">{t('home.import_1')}<br />{t('home.import_2')}</div>
            <p class="mt-3 leading-5 opacity-80">{t('home.import_desc')}</p>
            <div class="mt-auto pt-3 font-semibold flex items-center gap-1.5">{t('home.pick_folder')} <ArrowRight size={15} class="transition-transform group-hover:translate-x-1" /></div>
          </button>
        </div>
      {:else if curManga}
        <div class="flex items-end gap-4 mb-7">
          <div class="min-w-0">
            <div class="eyebrow mb-1.5">{t('home.shelf_count', { n: pad(curManga.chapters) })}</div>
            <h1 class="disp text-[42px] leading-[0.95] truncate">{curManga.name}</h1>
          </div>
          <div class="flex-1"></div>
          <button class="btn print shrink-0" onclick={() => importChapterFolder(curManga.id, curManga.name)}><FolderInput size={16} /> {t('home.add_chapter')}</button>
        </div>
      {/if}

      <div class="flex items-center gap-3 mb-4">
        <h2 class="disp text-[22px] leading-none">{sel === 'recent' ? t('home.h_recent') : t('home.h_chapters')}</h2>
        <span class="mono text-[12px]">{pad(cards.length)}</span>
        <span class="flex-1 border-t-[2.5px] border-ink"></span>
      </div>
      {#if !cards.length}
        <div class="border-[2.5px] border-dashed border-ink/50 py-12 text-center">
          <div class="font-semibold">{t('home.no_chapters')}</div>
          <div class="mono text-[11.5px] muted mt-1">{t('home.no_chapters_sub')}</div>
        </div>
      {/if}
      <div class="grid gap-x-6 gap-y-7" style="grid-template-columns:repeat(auto-fill,minmax(150px,1fr))">
        {#each cards as c (c.ch.id)}
          {@const done = c.ch.pages > 0 && c.ch.cleaned === c.ch.pages}
          <div class="group relative text-left cursor-pointer" role="button" tabindex="0"
            onclick={() => app.openChapter(c.ch.id, c.ch.name, c.manga)} onkeydown={(e) => e.key === 'Enter' && app.openChapter(c.ch.id, c.ch.name, c.manga)}>
            <div class="relative bg-white border-[2px] border-ink aspect-[3/4] overflow-hidden shadow-[5px_5px_0_var(--color-ink)] transition-[transform,box-shadow] duration-100 group-hover:-translate-x-0.5 group-hover:-translate-y-0.5 group-hover:shadow-[8px_8px_0_var(--color-ink)]">
              {#if c.thumb}<img src={thumbUrl(c.thumb, 1)} alt="" class="w-full h-full object-cover object-top" draggable="false" />{/if}
              <button class="absolute top-0 left-0 w-8 h-8 grid place-items-center bg-ink text-paper hover:bg-red opacity-0 group-hover:opacity-100" aria-label={t('common.remove')} data-tip={t('home.remove_shelf')} onclick={(e) => delChapter(c, e)}><Trash2 size={14} /></button>
              <button class="absolute top-0 left-8 w-8 h-8 grid place-items-center bg-ink text-paper hover:bg-blue opacity-0 group-hover:opacity-100 border-l border-paper/30" aria-label={t('home.rename')} data-tip={t('home.rename')} onclick={(e) => { e.stopPropagation(); renId = c.ch.id; renDraft = c.ch.name; }}><Pencil size={13} /></button>
            </div>
            {#if done}<span class="absolute -right-3 top-3"><Stamp size={54} /></span>{/if}
            <!-- ilerleme: temiz sayfa sayısı, mürekkep dolgulu şerit -->
            <div class="mt-3 h-[9px] border-[1.5px] border-ink bg-sheet relative"><span class="absolute inset-y-0 left-0 {done ? 'bg-ink' : 'tone'}" style="width:{c.ch.pages ? (c.ch.cleaned / c.ch.pages) * 100 : 0}%"></span></div>
            <div class="mt-1.5 flex items-baseline gap-2">
              {#if renId === c.ch.id}
                <!-- svelte-ignore a11y_autofocus, a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
                <input class="field !h-[24px] !px-1.5 flex-1 min-w-0 font-semibold" bind:value={renDraft} autofocus onfocus={(e) => (e.currentTarget as HTMLInputElement).select()} onclick={(e) => e.stopPropagation()} onblur={() => commitRename(c)}
                  onkeydown={(e) => { e.stopPropagation(); if (e.key === 'Enter') commitRename(c); if (e.key === 'Escape') renId = null; }} />
              {:else}
                <span class="font-semibold truncate flex-1">{c.ch.name}</span>
              {/if}
              <span class="mono text-[11px] shrink-0">{c.ch.cleaned}/{c.ch.pages}</span>
            </div>
            {#if sel === 'recent'}<div class="text-[11.5px] muted truncate">{c.manga}</div>{/if}
          </div>
        {/each}
      </div>
    </div>
  </main>
  {#if app.project && !heroVisible}
    <!-- kart kaydırılıp görünmez olunca: sağ altta masaya dönüş rozeti -->
    <button class="absolute right-8 bottom-8 z-20 koma shadow-[5px_5px_0_var(--color-ink)] flex items-stretch slidein group hover:bg-ink hover:text-paper transition-colors" onclick={close}>
      {#if app.page}<span class="w-[46px] border-r-[2.5px] border-ink bg-white overflow-hidden"><img src={thumbUrl(app.page.id, app.page.rev)} alt="" class="w-full h-full object-cover object-top" draggable="false" /></span>{/if}
      <span class="flex items-center gap-2.5 px-4 h-[54px]"><ArrowLeft size={16} strokeWidth={2.5} /><span class="disp text-[18px] leading-none">{t('home.back_page', { n: pad(app.index + 1) })}</span><span class="kbd opacity-70">ESC</span></span>
    </button>
  {/if}
</div>

<style>
  .deskmat {
    background-image:
      linear-gradient(#12121216 1px, transparent 1px), linear-gradient(90deg, #12121216 1px, transparent 1px),
      linear-gradient(#1212120b 1px, transparent 1px), linear-gradient(90deg, #1212120b 1px, transparent 1px);
    background-size: 25px 25px, 25px 25px, 5px 5px, 5px 5px;
  }
</style>
