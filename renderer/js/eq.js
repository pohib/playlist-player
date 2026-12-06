// Эквалайзер (5 полос) и спектр (40 полос по реальному FFT)
import { clamp } from './util.js';

export const EQ = { defaultFreqs: [60, 230, 910, 3600, 14000], maxGain: 12, minF: 20, maxF: 20000, minQ: 0.3, maxQ: 10 };
export const EQ_PRESETS = [
  { name: 'Плоский', gains: [0, 0, 0, 0, 0] }, { name: 'Бас', gains: [6, 4, 0, -1, -2] }, { name: 'Высокие', gains: [-2, -1, 0, 4, 6] },
  { name: 'Вокал', gains: [-2, 0, 4, 3, -1] }, { name: 'Рок', gains: [5, 3, -2, 3, 5] }, { name: 'Поп', gains: [-1, 3, 4, 2, -1] },
  { name: 'Электроника', gains: [5, 2, -1, 3, 4] }, { name: 'Классика', gains: [3, 2, -1, 2, 3] },
];
const KEY = 'eq.state.v1';

export class EqualizerModel {
  constructor() {
    this.enabled = true; this.gains = [0, 0, 0, 0, 0]; this.freqs = [...EQ.defaultFreqs]; this.q = [1, 1, 1, 1, 1]; this.presetName = null; this.userPresets = [];
    try { const s = JSON.parse(localStorage.getItem(KEY)); if (s) Object.assign(this, { enabled: s.enabled ?? true, gains: s.gains?.length === 5 ? s.gains : this.gains,
      freqs: s.freqs?.length === 5 ? s.freqs.map((f) => clamp(f, EQ.minF, EQ.maxF)) : this.freqs, q: s.q?.length === 5 ? s.q.map((v) => clamp(v, EQ.minQ, EQ.maxQ)) : this.q,
      presetName: s.presetName ?? null, userPresets: s.userPresets || [] }); } catch {}
    this.nodes = null; this.pre = null; this.listeners = new Set();
  }
  get allPresets() { return [...EQ_PRESETS, ...this.userPresets]; }
  isUser(n) { return this.userPresets.some((p) => p.name === n); }
  onChange(fn) { this.listeners.add(fn); return () => this.listeners.delete(fn); }
  save() { try { localStorage.setItem(KEY, JSON.stringify({ enabled: this.enabled, gains: this.gains, freqs: this.freqs, q: this.q, presetName: this.presetName, userPresets: this.userPresets })); } catch {} this.apply(); this.listeners.forEach((f) => f()); }

  /** Создаёт цепочку фильтров внутри AudioContext. Возвращает [вход, выход]. */
  build(ctx) {
    this.nodes = [0, 1, 2, 3, 4].map((i) => { const f = ctx.createBiquadFilter(); f.type = i === 0 ? 'lowshelf' : i === 4 ? 'highshelf' : 'peaking'; return f; });
    this.nodes.reduce((a, b) => (a.connect(b), b));
    this.pre = ctx.createGain(); this.nodes[4].connect(this.pre);
    this.apply();
    return [this.nodes[0], this.pre];
  }
  apply() {
    if (!this.nodes) return;
    const t = this.nodes[0].context.currentTime;
    this.nodes.forEach((f, i) => { f.frequency.setTargetAtTime(this.freqs[i], t, 0.01); f.Q.setTargetAtTime(this.q[i], t, 0.01); f.gain.setTargetAtTime(this.enabled ? this.gains[i] : 0, t, 0.01); });
    // как в iOS: globalGain = -max(0, maxGain) * 0.7 dB — защита от клиппинга
    const db = this.enabled ? -Math.max(0, ...this.gains) * 0.7 : 0;
    this.pre.gain.setTargetAtTime(Math.pow(10, db / 20), t, 0.01);
  }
  setEnabled(v) { this.enabled = v; this.save(); }
  setGain(i, v) { const g = clamp(Math.round(v * 2) / 2, -EQ.maxGain, EQ.maxGain); if (g === this.gains[i]) return; this.presetName = null; this.gains[i] = g; this.save(); }
  freqRange(i) { return [i === 0 ? EQ.minF : this.freqs[i - 1] * 1.03, i === 4 ? EQ.maxF : this.freqs[i + 1] / 1.03]; }
  setFreq(i, f) { const [lo, hi] = this.freqRange(i); const n = clamp(f, lo, hi); if (Math.abs(n - this.freqs[i]) < 0.1) return; this.presetName = null; this.freqs[i] = n; this.save(); }
  setQ(i, v) { this.presetName = null; this.q[i] = clamp(v, EQ.minQ, EQ.maxQ); this.save(); }
  reset() { this.presetName = 'Плоский'; this.gains = [0, 0, 0, 0, 0]; this.freqs = [...EQ.defaultFreqs]; this.q = [1, 1, 1, 1, 1]; this.save(); }
  applyPreset(name) {
    const p = this.allPresets.find((x) => x.name === name); if (!p) return;
    this.presetName = name; this.gains = [...p.gains]; this.freqs = p.freqs?.length === 5 ? [...p.freqs] : [...EQ.defaultFreqs]; this.q = p.q?.length === 5 ? [...p.q] : [1, 1, 1, 1, 1]; this.save();
  }
  saveUserPreset(raw) {
    const name = raw.trim(); if (!name || EQ_PRESETS.some((p) => p.name.toLowerCase() === name.toLowerCase())) return false;
    this.userPresets = this.userPresets.filter((p) => p.name.toLowerCase() !== name.toLowerCase());
    this.userPresets.push({ name, gains: [...this.gains], freqs: [...this.freqs], q: [...this.q] }); this.presetName = name; this.save(); return true;
  }
  deleteUserPreset(name) { this.userPresets = this.userPresets.filter((p) => p.name !== name); if (this.presetName === name) this.presetName = null; this.save(); }
}

export const BARS = 40;
export class SpectrumModel {
  constructor() { this.bars = new Float32Array(BARS); this.analyser = null; this.buf = null; this.sr = 48000; }
  attach(analyser, sr) { this.analyser = analyser; this.sr = sr; this.buf = new Float32Array(analyser.frequencyBinCount); this.edges = null; }
  reset() { this.bars.fill(0); }
  /** Читает FFT и обновляет 40 логарифмических полос 40 Гц…16 кГц */
  update() {
    const a = this.analyser; if (!a) return this.decay();
    a.getFloatFrequencyData(this.buf);
    const n = this.buf.length, binHz = this.sr / (2 * n);
    if (!this.edges) { this.edges = []; for (let i = 0; i <= BARS; i++) this.edges.push(40 * Math.pow(16000 / 40, i / BARS) / binHz); }
    let any = false;
    for (let i = 0; i < BARS; i++) {
      const lo = Math.max(1, Math.floor(this.edges[i])), hi = Math.min(n - 1, Math.max(lo, Math.ceil(this.edges[i + 1]) - 1));
      let m = -Infinity; for (let k = lo; k <= hi; k++) if (this.buf[k] > m) m = this.buf[k];
      let lvl = clamp((m + 88) / 62, 0, 1); lvl = Math.pow(lvl, 1.35) * (0.82 + 0.28 * i / BARS);
      lvl = clamp(lvl, 0, 1); if (lvl > 0.01) any = true;
      this.bars[i] = lvl > this.bars[i] ? this.bars[i] + (lvl - this.bars[i]) * 0.65 : this.bars[i] * 0.84 + lvl * 0.16;
    }
    if (!any) this.decay();
  }
  decay() { for (let i = 0; i < BARS; i++) this.bars[i] = this.bars[i] < 0.01 ? 0 : this.bars[i] * 0.8; }
}
