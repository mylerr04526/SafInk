<script lang="ts">
  // Çalışma masası: üstte araç şeridi, kenarlarda gerçek cetveller, altında kesme matı ızgarası ve tuval.
  import { app } from '../lib/store.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import Canvas from './Canvas.svelte';
  import ContextBar from './ContextBar.svelte';
  import ToolRail from './ToolRail.svelte';
  import StageHud from './StageHud.svelte';
  import Ruler from '../ui/Ruler.svelte';
  import ContactSheet from './ContactSheet.svelte';
</script>

<main class="koma overflow-hidden bg-desk">
  {#if app.page}
    <ContextBar />
    <div class="absolute left-0 top-[40px] w-[22px] h-[22px] bg-ink z-10"></div>
    <div class="absolute left-[22px] right-0 top-[40px] h-[22px] bg-sheet border-b-[1.5px] border-ink z-10 overflow-hidden"><Ruler dir="h" /></div>
    <div class="absolute left-0 top-[62px] bottom-0 w-[22px] bg-sheet border-r-[1.5px] border-ink z-10 overflow-hidden"><Ruler dir="v" /></div>
  {/if}
  <!-- desk-view: kütüphaneye geçerken bu mat küçülüp "masada" kartına iner (lib/morph.ts); kütüphane açıkken ad kartta -->
  <div class="mat absolute {app.page ? 'left-[22px] top-[62px]' : 'left-0 top-0'} right-0 bottom-0"
    style="view-transition-name:{app.project && app.dialog !== 'start' && !app.sheet ? 'desk-view' : 'none'}">
    <Canvas />
    {#if app.page}
      <ToolRail />
      <StageHud />
    {/if}
  </div>
  {#if app.sheet && app.project}<ContactSheet />{/if}
  {#if app.ui.layout === 'wheel' && app.page && !app.sheet && !app.wheel}
    <span class="absolute right-4 bottom-4 z-10 tag bg-sheet pointer-events-none mono">{t('wheel.hint')}</span>
  {/if}
</main>

<style>
  .mat {
    background-image:
      linear-gradient(#12121216 1px, transparent 1px), linear-gradient(90deg, #12121216 1px, transparent 1px),
      linear-gradient(#1212120b 1px, transparent 1px), linear-gradient(90deg, #1212120b 1px, transparent 1px);
    background-size: 100px 100px, 100px 100px, 20px 20px, 20px 20px;
  }
</style>
