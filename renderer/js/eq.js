// Восьмиполосный параметрический эквалайзер и спектр (40 полос по реальному FFT)
import { clamp } from './util.js';

export const EQ = { defaultFreqs: [32, 90, 220, 520, 1200, 3000, 7200, 16000], maxGain: 18, minF: 20, maxF: 20000, minQ: 0.1, maxQ: 18, bands: 8 };
const BAND_TYPES = ['peaking', 'lowshelf', 'highshelf', 'notch', 'lowpass', 'highpass'];
const expandLegacyBands = (values, fallback) => values?.length === 8 ? [...values] : values?.length === 5 ? [values[0], values[0], values[1], values[2], values[3], values[3], values[4], values[4]] : [...fallback];
export const EQ_PRESETS = [
  { name: 'Плоский', gains: [0, 0, 0, 0, 0] }, { name: 'Бас', gains: [6, 4, 0, -1, -2] }, { name: 'Высокие', gains: [-2, -1, 0, 4, 6] },
  { name: 'Вокал', gains: [-2, 0, 4, 3, -1] }, { name: 'Рок', gains: [5, 3, -2, 3, 5] }, { name: 'Поп', gains: [-1, 3, 4, 2, -1] },
  { name: 'Электроника', gains: [5, 2, -1, 3, 4] }, { name: 'Классика', gains: [3, 2, -1, 2, 3] },
];
const KEY = 'eq.state.v1';

export class EqualizerModel {
  constructor() {
    this.enabled = true; this.gains = Array(EQ.bands).fill(0); this.freqs = [...EQ.defaultFreqs]; this.q = Array(EQ.bands).fill(1); this.types = Array(EQ.bands).fill('peaking'); this.presetName = null; this.userPresets = []; this.outputGain = 0;
    try { const s = JSON.parse(localStorage.getItem(KEY)); if (s) Object.assign(this, { enabled: s.enabled ?? true, gains: expandLegacyBands(s.gains, this.gains),
      freqs: (s.freqs?.length === EQ.bands ? s.freqs : this.freqs).map((f) => clamp(f, EQ.minF, EQ.maxF)), q: expandLegacyBands(s.q, this.q).map((v) => clamp(v, EQ.minQ, EQ.maxQ)),
      types: s.types?.length === EQ.bands ? s.types.map((v) => BAND_TYPES.includes(v) ? v : 'peaking') : this.types,
      outputGain: clamp(Number(s.outputGain) || 0, -18, 18), presetName: s.presetName ?? null, userPresets: (s.userPresets || []).map((p) => ({ ...p, gains: expandLegacyBands(p.gains, this.gains), freqs: p.freqs?.length === EQ.bands ? [...p.freqs] : [...this.freqs], q: expandLegacyBands(p.q, this.q), types: p.types?.length === EQ.bands ? p.types : this.types })) }); } catch {}
    this.nodes = null; this.pre = null; this.listeners = new Set();
  }
  get allPresets() { return [...EQ_PRESETS, ...this.userPresets]; }
  isUser(n) { return this.userPresets.some((p) => p.name === n); }
  onChange(fn) { this.listeners.add(fn); return () => this.listeners.delete(fn); }
  save() { try { localStorage.setItem(KEY, JSON.stringify({ enabled: this.enabled, gains: this.gains, freqs: this.freqs, q: this.q, types: this.types, outputGain: this.outputGain, presetName: this.presetName, userPresets: this.userPresets })); } catch {} this.apply(); this.listeners.forEach((f) => f()); }

  /** Создаёт цепочку фильтров внутри AudioContext. Возвращает [вход, выход]. */
  build(ctx) {
    this.nodes = Array.from({ length: EQ.bands }, (_, i) => { const f = ctx.createBiquadFilter(); f.type = this.types[i]; return f; });
    this.nodes.reduce((a, b) => (a.connect(b), b));
    this.pre = ctx.createGain(); this.nodes[this.nodes.length - 1].connect(this.pre);
    this.apply();
    return [this.nodes[0], this.pre];
  }
  apply() {
    if (!this.nodes) return;
    const t = this.nodes[0].context.currentTime;
    this.nodes.forEach((f, i) => { f.type = this.types[i]; f.frequency.setTargetAtTime(this.freqs[i], t, 0.01); f.Q.setTargetAtTime(this.q[i], t, 0.01); f.gain.setTargetAtTime(this.enabled && !['lowpass', 'highpass'].includes(this.types[i]) ? this.gains[i] : 0, t, 0.01); });
    // как в iOS: globalGain = -max(0, maxGain) * 0.7 dB — защита от клиппинга
    const db = (this.enabled ? -Math.max(0, ...this.gains) * 0.7 : 0) + this.outputGain;
    this.pre.gain.setTargetAtTime(Math.pow(10, db / 20), t, 0.01);
  }
  setEnabled(v) { this.enabled = v; this.save(); }
  setOutputGain(v) { const n = clamp(Math.round(v * 2) / 2, -18, 18); if (n === this.outputGain) return; this.outputGain = n; this.save(); }
  setGain(i, v) { const g = clamp(Math.round(v * 2) / 2, -EQ.maxGain, EQ.maxGain); if (g === this.gains[i]) return; this.presetName = null; this.gains[i] = g; this.save(); }
  freqRange(i) { return [i === 0 ? EQ.minF : Math.max(EQ.minF, this.freqs[i - 1] * 1.025), i === EQ.bands - 1 ? EQ.maxF : Math.min(EQ.maxF, this.freqs[i + 1] / 1.025)]; }
  setFreq(i, f) { const [lo, hi] = this.freqRange(i); const n = clamp(f, lo, hi); if (Math.abs(n - this.freqs[i]) < 0.1) return; this.presetName = null; this.freqs[i] = n; this.save(); }
  setQ(i, v) { this.presetName = null; this.q[i] = clamp(v, EQ.minQ, EQ.maxQ); this.save(); }
  reset() { this.presetName = 'Плоский'; this.gains = Array(EQ.bands).fill(0); this.freqs = [...EQ.defaultFreqs]; this.q = Array(EQ.bands).fill(1); this.types = Array(EQ.bands).fill('peaking'); this.outputGain = 0; this.save(); }
  applyPreset(name) {
    const p = this.allPresets.find((x) => x.name === name); if (!p) return;
    this.presetName = name; this.gains = expandLegacyBands(p.gains, Array(EQ.bands).fill(0)); this.freqs = p.freqs?.length === EQ.bands ? [...p.freqs] : [...EQ.defaultFreqs]; this.q = expandLegacyBands(p.q, Array(EQ.bands).fill(1)); this.types = p.types?.length === EQ.bands ? [...p.types] : Array(EQ.bands).fill('peaking'); this.save();
  }
  saveUserPreset(raw) {
    const name = raw.trim(); if (!name || EQ_PRESETS.some((p) => p.name.toLowerCase() === name.toLowerCase())) return false;
    this.userPresets = this.userPresets.filter((p) => p.name.toLowerCase() !== name.toLowerCase());
    this.userPresets.push({ name, gains: [...this.gains], freqs: [...this.freqs], q: [...this.q], types: [...this.types] }); this.presetName = name; this.save(); return true;
  }
  setType(i, type) { if (!BAND_TYPES.includes(type) || this.types[i] === type) return; this.types[i] = type; this.presetName = null; this.save(); }
  deleteUserPreset(name) { this.userPresets = this.userPresets.filter((p) => p.name !== name); if (this.presetName === name) this.presetName = null; this.save(); }
}

export const BARS = 64;
export class SpectrumModel {
  constructor() { this.bars = new Float32Array(BARS); this.peaks = new Float32Array(BARS); this.analyser = null; this.buf = null; this.sr = 48000; }
  attach(analyser, sr) { this.analyser = analyser; this.sr = sr; this.buf = new Float32Array(analyser.frequencyBinCount); this.edges = null; }
  reset() { this.bars.fill(0); this.peaks.fill(0); }
  /** Читает FFT и обновляет 64 логарифмические полосы 40 Гц…16 кГц с удержанием пиков. */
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
      this.bars[i] = lvl > this.bars[i] ? this.bars[i] + (lvl - this.bars[i]) * 0.72 : this.bars[i] * 0.88 + lvl * 0.12;
      if (this.bars[i] >= this.peaks[i]) this.peaks[i] = this.bars[i];
      else this.peaks[i] = Math.max(this.bars[i], this.peaks[i] - 0.0035);
    }
    if (!any) this.decay();
  }
  decay() { for (let i = 0; i < BARS; i++) { this.bars[i] = this.bars[i] < 0.01 ? 0 : this.bars[i] * 0.8; this.peaks[i] = Math.max(this.bars[i], this.peaks[i] - 0.0035); } }
}
