// Arayüz sesleri: dosya yok, Web Audio ile anlık üretilir (lisans/boyut derdi yok). Çok kısık; Tercihler ▸ Arayüz'den kapatılır.
// stamp: sayfa temizlenince mühür "tak"ı + kâğıt şaplağı; bell: bölüm bitince tek, yumuşak bir zil.
let ac: AudioContext | null = null;
let out: GainNode | null = null;
let noise: AudioBuffer | null = null;

function ctx() {
  if (!ac) {
    ac = new AudioContext();
    const comp = ac.createDynamicsCompressor();
    comp.threshold.value = -18;
    out = ac.createGain();
    out.gain.value = 0.32;
    out.connect(comp);
    comp.connect(ac.destination);
    noise = ac.createBuffer(1, ac.sampleRate, ac.sampleRate);
    const d = noise.getChannelData(0);
    for (let i = 0; i < d.length; i++) d[i] = Math.random() * 2 - 1;
  }
  if (ac.state === 'suspended') ac.resume().catch(() => {});
  return ac;
}

function hit(t: number, type: BiquadFilterType, freq: number, dur: number, v: number) {
  const a = ac!, s = a.createBufferSource(), f = a.createBiquadFilter(), g = a.createGain();
  s.buffer = noise; f.type = type; f.frequency.value = freq;
  g.gain.setValueAtTime(v, t); g.gain.exponentialRampToValueAtTime(0.0001, t + dur);
  s.connect(f); f.connect(g); g.connect(out!); s.start(t, Math.random() * 0.5); s.stop(t + dur + 0.05);
}

export const sfx = {
  enabled: true,
  stamp() {
    if (!this.enabled) return;
    try {
      const a = ctx(), t = a.currentTime + 0.01;
      const o = a.createOscillator(), g = a.createGain();
      o.frequency.setValueAtTime(92, t); o.frequency.exponentialRampToValueAtTime(36, t + 0.12);
      g.gain.setValueAtTime(0.9, t); g.gain.exponentialRampToValueAtTime(0.0001, t + 0.32);
      o.connect(g); g.connect(out!); o.start(t); o.stop(t + 0.35);
      hit(t, 'lowpass', 2400, 0.11, 0.45);            // kâğıt şaplağı
      hit(t + 0.06, 'bandpass', 3800, 0.22, 0.06);    // kâğıt hışırtısı
    } catch {}
  },
  bell() {
    if (!this.enabled) return;
    try {
      const a = ctx(), t = a.currentTime + 0.02;
      [[76, 0], [83, 0.09], [88, 0.18]].forEach(([m, d]) => {
        const f = 440 * Math.pow(2, (m - 69) / 12);
        const car = a.createOscillator(), mod = a.createOscillator(), mg = a.createGain(), g = a.createGain();
        car.frequency.value = f; mod.frequency.value = f * 3.5;
        mg.gain.setValueAtTime(f * 0.9, t + d); mg.gain.exponentialRampToValueAtTime(1, t + d + 0.5);
        mod.connect(mg); mg.connect(car.frequency);
        g.gain.setValueAtTime(0, t + d); g.gain.linearRampToValueAtTime(0.22, t + d + 0.005); g.gain.exponentialRampToValueAtTime(0.0001, t + d + 2.4);
        car.connect(g); g.connect(out!);
        car.start(t + d); mod.start(t + d); car.stop(t + d + 2.5); mod.stop(t + d + 2.5);
      });
    } catch {}
  },
};
