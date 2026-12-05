// Masa ↔ kütüphane geçişi: View Transitions ile masa küçülüp kütüphanedeki "masada" kartına iner, dönüşte oradan büyür.
// view-transition-name "desk-view" aynı anda yalnızca bir öğede bulunur (masada Desk'in matı, kütüphanede kartın çerçevesi).
// Desteklemeyen motorlarda (eski WebKitGTK) ya da "hareketi azalt" açıkken anında geçer.
import { flushSync } from 'svelte';

export function morph(change: () => void) {
  const d = document as any;
  const reduce = typeof matchMedia !== 'undefined' && matchMedia('(prefers-reduced-motion: reduce)').matches;
  if (!d.startViewTransition || reduce) { change(); return; }
  try {
    d.startViewTransition(() => { change(); flushSync(); });
  } catch { change(); }
}
