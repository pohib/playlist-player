// Восьмиполосный параметрический эквалайзер и спектр (40 полос по реальному FFT)
import { clamp } from './util.js';

export function qToOctaves(q) { return 2 * Math.asinh(1 / (2 * clamp(Number(q) || 1, EQ.minQ, EQ.maxQ))) / Math.LN2; }
export function octavesToQ(octaves) { return clamp(1 / (2 * Math.sinh(Math.max(0.01, Number(octaves) || 0.01) * Math.LN2 / 2)), EQ.minQ, EQ.maxQ); }

// Разворачивает фазу, устраняя скачки ±π между соседними частотными отсчётами.
export function unwrapPhaseRadians(values) {
  const result = new Float32Array(values.length);
  let offset = 0, previous = values.length ? Number(values[0]) || 0 : 0;
  for (let i = 0; i < values.length; i++) {
    const current = Number(values[i]) || 0;
    if (i) {
      const delta = current - previous;
      if (delta > Math.PI) offset -= Math.PI * 2;
      else if (delta < -Math.PI) offset += Math.PI * 2;
    }
    result[i] = current + offset;
    previous = current;
  }
  return result;
}

// Сравнивает реальный отклик полос в dB и оценивает встречные коррекции.
// Для последовательных фильтров dB складываются, поэтому разница "с/без полосы"
// точно показывает её вклад в общую АЧХ на каждой частоте.
export function analyzeBandInteraction(responses, activeBands, selectedBand = 0) {
  const length = responses[0]?.length || 0;
  const bandDb = responses.map((response, band) => {
    const values = new Float32Array(length);
    for (let i = 0; i < length; i++) {
      const magnitude = Number(response[i]);
      values[i] = Number.isFinite(magnitude) && magnitude > 0
        ? 20 * Math.log10(magnitude) : 0;
    }
    return values;
  });
  const totalDb = new Float32Array(length), withoutSelectedDb = new Float32Array(length);
  const boostDb = new Float32Array(length), cutDb = new Float32Array(length), cancellationDb = new Float32Array(length);
  for (let i = 0; i < length; i++) {
    let total = 0, without = 0, boost = 0, cut = 0;
    for (let band = 0; band < bandDb.length; band++) {
      if (!activeBands[band]) continue;
      const value = bandDb[band][i];
      total += value;
      if (band !== selectedBand) without += value;
      if (value > 0) boost += value; else cut -= value;
    }
    totalDb[i] = total; withoutSelectedDb[i] = without;
    boostDb[i] = boost; cutDb[i] = cut; cancellationDb[i] = Math.min(boost, cut);
  }
  return { bandDb, totalDb, withoutSelectedDb, boostDb, cutDb, cancellationDb };
}

// RBJ cookbook coefficients used to estimate the exact cascaded magnitude response.
function biquadCoefficients(type, frequency, q, gainDb, sampleRate) {
  const w = 2 * Math.PI * clamp(frequency, 1, sampleRate * 0.49) / sampleRate;
  const cos = Math.cos(w), sin = Math.sin(w), alpha = sin / (2 * clamp(q, EQ.minQ, EQ.maxQ));
  const A = Math.pow(10, gainDb / 40);
  let b0 = 1, b1 = 0, b2 = 0, a0 = 1, a1 = 0, a2 = 0;
  if (type === 'lowpass') { b0=(1-cos)/2; b1=1-cos; b2=b0; a0=1+alpha; a1=-2*cos; a2=1-alpha; }
  else if (type === 'highpass') { b0=(1+cos)/2; b1=-(1+cos); b2=b0; a0=1+alpha; a1=-2*cos; a2=1-alpha; }
  else if (type === 'notch') { b0=1; b1=-2*cos; b2=1; a0=1+alpha; a1=-2*cos; a2=1-alpha; }
  else if (type === 'bandpass') { b0=alpha; b1=0; b2=-alpha; a0=1+alpha; a1=-2*cos; a2=1-alpha; }
  else if (type === 'allpass') { b0=1-alpha; b1=-2*cos; b2=1+alpha; a0=1+alpha; a1=-2*cos; a2=1-alpha; }
  else if (type === 'peaking') { b0=1+alpha*A; b1=-2*cos; b2=1-alpha*A; a0=1+alpha/A; a1=-2*cos; a2=1-alpha/A; }
  else if (type === 'lowshelf' || type === 'highshelf') {
    const beta = 2 * Math.sqrt(A) * sin / Math.SQRT2;
    if (type === 'lowshelf') {
      b0=A*((A+1)-(A-1)*cos+beta); b1=2*A*((A-1)-(A+1)*cos); b2=A*((A+1)-(A-1)*cos-beta);
      a0=(A+1)+(A-1)*cos+beta; a1=-2*((A-1)+(A+1)*cos); a2=(A+1)+(A-1)*cos-beta;
    } else {
      b0=A*((A+1)+(A-1)*cos+beta); b1=-2*A*((A-1)+(A+1)*cos); b2=A*((A+1)+(A-1)*cos-beta);
      a0=(A+1)-(A-1)*cos+beta; a1=2*((A-1)-(A+1)*cos); a2=(A+1)-(A-1)*cos-beta;
    }
  }
  return [b0/a0,b1/a0,b2/a0,a1/a0,a2/a0];
}
function biquadMagnitudeDb(coefficients, cosW, sinW, cos2W, sin2W) {
  const [b0,b1,b2,a1,a2]=coefficients;
  const nr=b0+b1*cosW+b2*cos2W, ni=-b1*sinW-b2*sin2W;
  const dr=1+a1*cosW+a2*cos2W, di=-a1*sinW-a2*sin2W;
  const magnitude=Math.hypot(nr,ni)/Math.max(1e-12,Math.hypot(dr,di));
  return 20*Math.log10(Math.max(1e-12,magnitude));
}
function makeResponseGrid(count, sampleRate, maxFrequency) {
  const frequencies=new Float32Array(count), cosW=new Float32Array(count), sinW=new Float32Array(count);
  const cos2W=new Float32Array(count), sin2W=new Float32Array(count);
  for(let i=0;i<count;i++) {
    const frequency=EQ.minF*Math.pow(maxFrequency/EQ.minF,i/(count-1)), w=2*Math.PI*frequency/sampleRate;
    const c=Math.cos(w), s=Math.sin(w);
    frequencies[i]=frequency; cosW[i]=c; sinW[i]=s; cos2W[i]=c*c-s*s; sin2W[i]=2*c*s;
  }
  return {frequencies,cosW,sinW,cos2W,sin2W};
}

/**
 * Calculate the unwrapped phase response of the active minimum-phase EQ chain.
 * Values are radians; the result uses the same logarithmic frequency grid as the
 * magnitude response, so UI overlays can share their x-axis without interpolation.
 */
export function calculateEqPhaseResponseRadians(state, { sampleRate = 48000, points = 2048 } = {}) {
  const count = Math.max(16, Math.floor(points));
  const maxFrequency = Math.min(EQ.maxF, sampleRate * 0.49);
  const grid=makeResponseGrid(count,sampleRate,maxFrequency), frequencies=grid.frequencies;
  const phaseRadians = new Float32Array(count);
  const butterworthQ = { 12:[.7071], 24:[.5412,1.3065], 36:[.5176,.7071,1.9319], 48:[.5098,.6013,.8999,2.5629] };
  const chains = [];
  if (state.enabled !== false) for (let band = 0; band < Math.min(EQ.maxBands, state.gains?.length || EQ.bands); band++) {
    if (state.bypassed?.[band]) continue;
    if (state.soloBand != null && state.soloBand !== band) continue;
    const type = state.types?.[band] || 'peaking';
    const frequency = state.freqs?.[band] || EQ.defaultFreqs[band];
    const q = state.q?.[band] || 1;
    const gain = Number(state.gains?.[band]) || 0;
    if (state.soloBand === band) chains.push([biquadCoefficients('bandpass', frequency, q, 0, sampleRate)]);
    else if (type === 'lowpass' || type === 'highpass') {
      const slope = [12,24,36,48].includes(Number(state.slopes?.[band])) ? Number(state.slopes[band]) : 12;
      chains.push(butterworthQ[slope].map((stageQ) => biquadCoefficients(type, frequency, stageQ * q, 0, sampleRate)));
    } else chains.push([biquadCoefficients(type, frequency, q, gain, sampleRate)]);
  }
  for (let i = 0; i < count; i++) {
    const frequency = EQ.minF * Math.pow(maxFrequency / EQ.minF, i / (count - 1));
    frequencies[i] = frequency;
    const c=grid.cosW[i], s=grid.sinW[i], c2=grid.cos2W[i], s2=grid.sin2W[i];
    let phase = 0;
    for (const chain of chains) for (const [b0,b1,b2,a1,a2] of chain) {
      const nr = b0 + b1*c + b2*c2;
      const ni = -b1*s - b2*s2;
      const dr = 1 + a1*c + a2*c2;
      const di = -a1*s - a2*s2;
      phase += Math.atan2(ni, nr) - Math.atan2(di, dr);
    }
    phaseRadians[i] = phase;
  }
  return { frequencies, phaseRadians: unwrapPhaseRadians(phaseRadians) };
}

/** Sample the real cascaded EQ response, respecting master, BYP and Solo states. */
export function calculateEqResponseDb(state, { sampleRate = 48000, points = 2048 } = {}) {
  const count=Math.max(16,Math.floor(points)), responseDb=new Float32Array(count);
  const maxFrequency=Math.min(EQ.maxF,sampleRate*.49), grid=makeResponseGrid(count,sampleRate,maxFrequency), frequencies=grid.frequencies;
  const butterworthQ={12:[.7071],24:[.5412,1.3065],36:[.5176,.7071,1.9319],48:[.5098,.6013,.8999,2.5629]};
  const active=state.enabled!==false;
  const chains=[], chainGainDb=[];
  if(active) for(let band=0;band<Math.min(EQ.maxBands,state.gains?.length||EQ.bands);band++) {
    if(state.bypassed?.[band]) continue;
    if(state.soloBand!=null && state.soloBand!==band) continue;
    const type=state.types?.[band]||'peaking', frequency=state.freqs?.[band]||EQ.defaultFreqs[band], q=state.q?.[band]||1, gain=Number(state.gains?.[band])||0;
    if(state.soloBand===band) { chains.push([biquadCoefficients('bandpass',frequency,q,0,sampleRate)]); chainGainDb.push(0); }
    else if(type==='lowpass'||type==='highpass') {
      const slope=[12,24,36,48].includes(Number(state.slopes?.[band]))?Number(state.slopes[band]):12;
      chains.push(butterworthQ[slope].map((stageQ)=>biquadCoefficients(type,frequency,stageQ*q,0,sampleRate))); chainGainDb.push(gain);
    } else { chains.push([biquadCoefficients(type,frequency,q,gain,sampleRate)]); chainGainDb.push(0); }
  }
  for(let i=0;i<count;i++) {
    let total=0;
    for(let band=0;band<chains.length;band++) {
      for(const coefficients of chains[band]) total+=biquadMagnitudeDb(coefficients,grid.cosW[i],grid.sinW[i],grid.cos2W[i],grid.sin2W[i]);
      total += chainGainDb[band];
    }
    responseDb[i]=total;
  }
  return { frequencies, responseDb };
}

/** Conservative EQ headroom estimate for a full-scale input, including output gain. */
export function calculateHeadroom(responseDb, outputGainDb=0, ceilingDb=-1) {
  let peakResponseDb=-Infinity;
  for(const raw of responseDb||[]) { const value=Number(raw); if(Number.isFinite(value)) peakResponseDb=Math.max(peakResponseDb,value); }
  if(!Number.isFinite(peakResponseDb)) peakResponseDb=0;
  // Zero-latency mode never applies automatic makeup/attenuation. Estimate the
  // actual output peak from the EQ response plus the user's explicit output gain.
  const autoGainDb = 0; // Kept in the result for backwards-compatible diagnostics.
  const outputPeakDb = peakResponseDb + Number(outputGainDb || 0);
  const headroomDb = ceilingDb - outputPeakDb;
  const clippingRiskDb = Math.max(0, -headroomDb);
  const unclamped = Number(outputGainDb || 0) - clippingRiskDb;
  const recommendedOutputGainDb = clamp(unclamped, -18, 18);
  return { peakResponseDb, autoGainDb, outputPeakDb, headroomDb, clippingRiskDb, recommendedOutputGainDb, limited: unclamped < -18 };
}

export const EQ = { defaultFreqs: [32, 90, 220, 520, 1200, 3000, 7200, 16000], maxGain: 18, minF: 20, maxF: 20000, minQ: 0.1, maxQ: 18, bands: 8, maxBands: 16 };
const BAND_TYPES = ['peaking', 'lowshelf', 'highshelf', 'notch', 'bandpass', 'allpass', 'lowpass', 'highpass'];
const soloStageCount = (active, type, slope, solo) => active && !solo && (type === 'lowpass' || type === 'highpass') ? ([12,24,36,48].includes(Number(slope)) ? Number(slope) / 12 : 1) : 1;
const expandLegacyBands = (values, fallback) => values?.length === 8 || (values?.length > 8 && values.length <= EQ.maxBands) ? [...values] : values?.length === 5 ? [values[0], values[0], values[1], values[2], values[3], values[3], values[4], values[4]] : [...fallback];
const normalizeBandArray = (values, fallback, map = (value) => value) => (Array.isArray(values) && values.length >= 1 && values.length <= EQ.maxBands ? values : fallback).map(map);
export const EQ_PRESETS = [
  { name: 'Плоский', gains: [0, 0, 0, 0, 0] }, { name: 'Бас', gains: [6, 4, 0, -1, -2] }, { name: 'Высокие', gains: [-2, -1, 0, 4, 6] },
  { name: 'Вокал', gains: [-2, 0, 4, 3, -1] }, { name: 'Рок', gains: [5, 3, -2, 3, 5] }, { name: 'Поп', gains: [-1, 3, 4, 2, -1] },
  { name: 'Электроника', gains: [5, 2, -1, 3, 4] }, { name: 'Классика', gains: [3, 2, -1, 2, 3] },
];
const KEY = 'eq.state.v1';

export class EqualizerModel {
  constructor() {
    this.enabled = true; this.gains = Array(EQ.bands).fill(0); this.freqs = [...EQ.defaultFreqs]; this.q = Array(EQ.bands).fill(1); this.types = Array(EQ.bands).fill('peaking'); this.slopes = Array(EQ.bands).fill(12); this.bypassed = Array(EQ.bands).fill(false); this.soloBand = null; this.presetName = null; this.userPresets = []; this.outputGain = 0;
    try {
      const s = JSON.parse(localStorage.getItem(KEY));
      if (s) {
        const gains = expandLegacyBands(s.gains, this.gains);
        const defaults = { gains, freqs: gains.map((_, i) => EQ.defaultFreqs[i] || Math.sqrt((EQ.defaultFreqs.at(-1) || 16000) * EQ.maxF)), q: gains.map(() => 1), types: gains.map(() => 'peaking'), slopes: gains.map(() => 12), bypassed: gains.map(() => false) };
        const normalizePreset = (p) => {
          const pg = expandLegacyBands(p.gains, defaults.gains);
          const preset = { ...p, gains: pg, freqs: normalizeBandArray(p.freqs, pg.map((_, i) => defaults.freqs[i] || Math.sqrt(EQ.defaultFreqs.at(-1) * EQ.maxF)), (v) => clamp(Number(v) || EQ.minF, EQ.minF, EQ.maxF)), q: normalizeBandArray(p.q, pg.map(() => 1), (v) => clamp(Number(v) || 1, EQ.minQ, EQ.maxQ)), types: normalizeBandArray(p.types, pg.map(() => 'peaking'), (v) => BAND_TYPES.includes(v) ? v : 'peaking'), slopes: normalizeBandArray(p.slopes, pg.map(() => 12), (v) => [12,24,36,48].includes(Number(v)) ? Number(v) : 12), bypassed: normalizeBandArray(p.bypassed, pg.map(() => false), Boolean) };
          for (const key of ['freqs','q','types','slopes','bypassed']) if (preset[key].length !== pg.length) preset[key] = key === 'freqs' ? pg.map((_, i) => EQ.defaultFreqs[i] || Math.sqrt(EQ.defaultFreqs.at(-1) * EQ.maxF)) : key === 'q' ? pg.map(() => 1) : key === 'types' ? pg.map(() => 'peaking') : key === 'slopes' ? pg.map(() => 12) : pg.map(() => false);
          return preset;
        };
        Object.assign(this, {
          enabled: s.enabled ?? true, gains,
          freqs: normalizeBandArray(s.freqs, defaults.freqs, (v) => clamp(Number(v) || EQ.minF, EQ.minF, EQ.maxF)),
          q: normalizeBandArray(s.q, defaults.q, (v) => clamp(Number(v) || 1, EQ.minQ, EQ.maxQ)),
          types: normalizeBandArray(s.types, defaults.types, (v) => BAND_TYPES.includes(v) ? v : 'peaking'),
          slopes: normalizeBandArray(s.slopes, defaults.slopes, (v) => [12,24,36,48].includes(Number(v)) ? Number(v) : 12),
          bypassed: normalizeBandArray(s.bypassed, defaults.bypassed, Boolean),
          outputGain: clamp(Number(s.outputGain) || 0, -18, 18), presetName: s.presetName ?? null,
          userPresets: (s.userPresets || []).map(normalizePreset)
        });
        const count = this.gains.length;
        for (const key of ['freqs','q','types','slopes','bypassed']) if (this[key].length !== count) this[key] = defaults[key].slice();
      }
    } catch {}
    this.nodes = null; this.stages = null; this.input = null; this.pre = null; this.appliedFilterValues = null; this.appliedStageGains = null; this.appliedOutputGain = null; this.headroom = calculateHeadroom(new Float32Array([0]), 0); this.listeners = new Set(); this.abSnapshots = { A: null, B: null }; this.abActive = null;
  }
  get allPresets() { return [...EQ_PRESETS, ...this.userPresets]; }
  isUser(n) { return this.userPresets.some((p) => p.name === n); }
  onChange(fn) { this.listeners.add(fn); return () => this.listeners.delete(fn); }
  save(keepAB = false) { if (!keepAB) this.abActive = null; try { localStorage.setItem(KEY, JSON.stringify({ enabled: this.enabled, gains: this.gains, freqs: this.freqs, q: this.q, types: this.types, slopes: this.slopes, bypassed: this.bypassed, outputGain: this.outputGain, presetName: this.presetName, userPresets: this.userPresets })); } catch {} this.apply(); this.listeners.forEach((f) => f()); }

  /** Создаёт цепочку фильтров внутри AudioContext. Возвращает [вход, выход]. */
  build(ctx) {
    this.input = ctx.createGain(); let previous = this.input;
    this.nodes = []; this.stages = []; this.filterChains = []; this.filterStageCounts = []; this.bandInputs = []; this.filterInputConnected = []; this.appliedFilterValues = []; this.appliedStageGains = [];
    for (let i = 0; i < EQ.maxBands; i++) {
      const chain = Array.from({ length: 4 }, () => ctx.createBiquadFilter());
      const dry = ctx.createGain(), wet = ctx.createGain(), sum = ctx.createGain();
      this.bandInputs.push(previous);
      previous.connect(dry);
      previous.connect(chain[0]);
      chain[0].connect(wet); wet.connect(sum); dry.connect(sum);
      this.nodes.push(chain[0]); this.filterChains.push(chain); this.filterStageCounts.push(1); this.filterInputConnected.push(true); this.appliedFilterValues.push(chain.map(() => ({ type:null, frequency:null, q:null, gain:null }))); this.appliedStageGains.push({ dry:null, wet:null });
      this.stages.push({ dry, wet, sum }); previous = sum;
    }
    this.pre = ctx.createGain(); previous.connect(this.pre); this.apply();
    return [this.input, this.pre];
  }
  apply() {
    if (!this.nodes) return;
    const t = this.nodes[0].context.currentTime;
    const butterworthQ = { 12:[0.7071], 24:[0.5412,1.3065], 36:[0.5176,0.7071,1.9319], 48:[0.5098,0.6013,0.8999,2.5629] };
    this.nodes.forEach((_, i) => {
      const chain = this.filterChains[i], active = i < this.gains.length;
      const type = active ? this.types[i] : 'peaking', isSlope = type === 'lowpass' || type === 'highpass';
      const activeStages = soloStageCount(active, type, this.slopes[i], this.soloBand === i);
      const processSignal = active && this.enabled && !this.bypassed[i] && (this.soloBand == null || this.soloBand === i);
      if (this.filterInputConnected[i] !== processSignal) {
        if (processSignal) this.bandInputs[i].connect(chain[0]);
        else this.bandInputs[i].disconnect(chain[0]);
        this.filterInputConnected[i] = processSignal;
      }
      if (this.filterStageCounts[i] !== activeStages) {
        chain.forEach((filter) => filter.disconnect());
        for (let stage = 0; stage < activeStages - 1; stage++) chain[stage].connect(chain[stage + 1]);
        chain[activeStages - 1].connect(this.stages[i].wet);
        this.filterStageCounts[i] = activeStages;
      }
      const solo = active && this.soloBand === i;
      chain.forEach((f, stage) => {
        const cached = this.appliedFilterValues[i][stage];
        const nextType = solo ? (stage === 0 ? 'bandpass' : 'peaking') : (stage < activeStages ? type : 'peaking');
        const nextFrequency = active ? this.freqs[i] : 1000;
        const nextQ = active ? (isSlope && !solo && stage < activeStages ? butterworthQ[this.slopes[i]][stage] * this.q[i] : this.q[i]) : 1;
        const nextGain = active && !solo && stage === 0 && !isSlope ? this.gains[i] : 0;
        if (cached.type !== nextType) { f.type = nextType; cached.type = nextType; }
        if (cached.frequency !== nextFrequency) { f.frequency.setTargetAtTime(nextFrequency, t, 0.01); cached.frequency = nextFrequency; }
        if (cached.q !== nextQ) { f.Q.setTargetAtTime(nextQ, t, 0.01); cached.q = nextQ; }
        if (cached.gain !== nextGain) { f.gain.setTargetAtTime(nextGain, t, 0.01); cached.gain = nextGain; }
      });
      const soloOther = this.soloBand != null && !solo, bypass = !active || !this.enabled || this.bypassed[i] || soloOther;
      const stageGains = this.appliedStageGains[i];
      const dryGain = bypass ? 1 : 0;
      const wetGain = active && this.enabled && !this.bypassed[i] && (this.soloBand == null || solo)
        ? (isSlope && !solo ? Math.pow(10, this.gains[i] / 20) : 1) : 0;
      if (stageGains.dry !== dryGain) { this.stages[i].dry.gain.setTargetAtTime(dryGain, t, 0.01); stageGains.dry = dryGain; }
      if (stageGains.wet !== wetGain) { this.stages[i].wet.gain.setTargetAtTime(wetGain, t, 0.01); stageGains.wet = wetGain; }
    });
    const response = calculateEqResponseDb(this, { sampleRate: this.nodes[0].context.sampleRate || 48000, points: 1024 });
    this.headroom = calculateHeadroom(response.responseDb, this.outputGain);
    // Zero-latency/minimum-phase mode must preserve the processed signal's level.
    // Headroom remains a diagnostic only; never auto-attenuate the whole mix after a Bell boost.
    if (this.appliedOutputGain !== this.outputGain) {
      this.pre.gain.setTargetAtTime(Math.pow(10, this.outputGain / 20), t, 0.01);
      this.appliedOutputGain = this.outputGain;
    }
  }
  setEnabled(v) { this.enabled = v; this.save(); }
  setOutputGain(v) { const n = clamp(Math.round(v * 2) / 2, -18, 18); if (n === this.outputGain) return; this.outputGain = n; this.save(); }
  setGain(i, v) { const g = clamp(Math.round(v * 10) / 10, -EQ.maxGain, EQ.maxGain); if (g === this.gains[i]) return; this.presetName = null; this.gains[i] = g; this.save(); }
  freqRange(i) { return [i === 0 ? EQ.minF : Math.max(EQ.minF, this.freqs[i - 1] * 1.025), i === this.gains.length - 1 ? EQ.maxF : Math.min(EQ.maxF, this.freqs[i + 1] / 1.025)]; }
  addBand(frequency = null, gain = 0, options = {}) {
    if (this.gains.length >= EQ.maxBands) return -1;
    let freq = Number(frequency);
    if (!Number.isFinite(freq) || freq <= 0) {
      const points = [EQ.minF, ...this.freqs, EQ.maxF];
      let widest = -1, midpoint = Math.sqrt(EQ.minF * EQ.maxF);
      for (let i = 0; i < points.length - 1; i++) {
        const width = Math.log(points[i + 1] / points[i]);
        if (width > widest) { widest = width; midpoint = Math.sqrt(points[i] * points[i + 1]); }
      }
      freq = midpoint;
    }
    freq = clamp(freq, EQ.minF, EQ.maxF);
    const index = this.freqs.findIndex((value) => value > freq);
    const at = index < 0 ? this.gains.length : index;
    const left = at ? this.freqs[at - 1] : EQ.minF, right = at < this.freqs.length ? this.freqs[at] : EQ.maxF;
    const safeLow = left * (at ? 1.025 : 1), safeHigh = right / (at < this.freqs.length ? 1.025 : 1);
    const safeFreq = safeLow <= safeHigh ? clamp(freq, safeLow, safeHigh) : Math.sqrt(left * right);
    const filterType = BAND_TYPES.includes(options.type) ? options.type : 'peaking';
    const values = { gains: clamp(Math.round(Number(gain || 0) * 2) / 2, -EQ.maxGain, EQ.maxGain), freqs: safeFreq, q: 1, types: filterType, slopes: [12,24,36,48].includes(Number(options.slope)) ? Number(options.slope) : 12, bypassed: false };
    for (const [key, value] of Object.entries(values)) this[key].splice(at, 0, value);
    this.soloBand = this.soloBand == null ? null : this.soloBand >= at ? this.soloBand + 1 : this.soloBand;
    this.presetName = null; this.save(); return at;
  }
  removeBand(i) {
    if (!Number.isInteger(i) || i < 0 || i >= this.gains.length || this.gains.length <= 1) return false;
    for (const key of ['gains','freqs','q','types','slopes','bypassed']) this[key].splice(i, 1);
    if (this.soloBand === i) this.soloBand = null; else if (this.soloBand != null && this.soloBand > i) this.soloBand--;
    this.presetName = null; this.save(); return true;
  }
  setBandParams(i, values = {}) {
    if (!Number.isInteger(i) || i < 0 || i >= this.gains.length || !values || typeof values !== 'object') return false;
    let changed = false;
    if (Object.hasOwn(values, 'freq')) {
      const [lo, hi] = this.freqRange(i), next = clamp(Number(values.freq), lo, hi);
      if (Number.isFinite(next) && Math.abs(next - this.freqs[i]) >= 0.1) { this.freqs[i] = next; changed = true; }
    }
    if (Object.hasOwn(values, 'gain') && !['bandpass','allpass'].includes(this.types[i])) {
      const next = clamp(Math.round(Number(values.gain) * 10) / 10, -EQ.maxGain, EQ.maxGain);
      if (Number.isFinite(next) && next !== this.gains[i]) { this.gains[i] = next; changed = true; }
    }
    if (Object.hasOwn(values, 'q')) {
      const next = clamp(Number(values.q), EQ.minQ, EQ.maxQ);
      if (Number.isFinite(next) && Math.abs(next - this.q[i]) > 1e-6) { this.q[i] = next; changed = true; }
    }
    if (!changed) return false;
    this.presetName = null;
    this.save();
    return true;
  }
  setFreq(i, f) { const [lo, hi] = this.freqRange(i); const n = clamp(f, lo, hi); if (Math.abs(n - this.freqs[i]) < 0.1) return; this.presetName = null; this.freqs[i] = n; this.save(); }
  setQ(i, v) { this.presetName = null; this.q[i] = clamp(v, EQ.minQ, EQ.maxQ); this.save(); }
  resetBand(i) {
    if (!Number.isInteger(i) || i < 0 || i >= this.gains.length) return false;
    const [lo, hi] = this.freqRange(i);
    const defaultFrequency = EQ.defaultFreqs[i] || Math.sqrt(lo * hi);
    this.gains[i] = 0; this.freqs[i] = clamp(defaultFrequency, lo, hi); this.q[i] = 1;
    this.types[i] = 'peaking'; this.slopes[i] = 12; this.bypassed[i] = false;
    if (this.soloBand === i) this.soloBand = null;
    this.presetName = null; this.save(); return true;
  }
  reset() { this.presetName = 'Плоский'; this.gains = Array(EQ.bands).fill(0); this.freqs = [...EQ.defaultFreqs]; this.q = Array(EQ.bands).fill(1); this.types = Array(EQ.bands).fill('peaking'); this.slopes = Array(EQ.bands).fill(12); this.bypassed = Array(EQ.bands).fill(false); this.soloBand = null; this.outputGain = 0; this.save(); }
  applyPreset(name) {
    const p = this.allPresets.find((x) => x.name === name); if (!p) return;
    const gains = expandLegacyBands(p.gains, Array(EQ.bands).fill(0));
    const defaults = { freqs: gains.map((_, i) => EQ.defaultFreqs[i] || Math.sqrt(EQ.defaultFreqs.at(-1) * EQ.maxF)), q: gains.map(() => 1), types: gains.map(() => 'peaking'), slopes: gains.map(() => 12), bypassed: gains.map(() => false) };
    const read = (key, map) => Array.isArray(p[key]) && p[key].length === gains.length ? p[key].map(map) : defaults[key];
    this.presetName = name; this.gains = gains;
    this.freqs = read('freqs', (v) => clamp(Number(v) || EQ.minF, EQ.minF, EQ.maxF));
    this.q = read('q', (v) => clamp(Number(v) || 1, EQ.minQ, EQ.maxQ));
    this.types = read('types', (v) => BAND_TYPES.includes(v) ? v : 'peaking');
    this.slopes = read('slopes', (v) => [12,24,36,48].includes(Number(v)) ? Number(v) : 12);
    this.bypassed = read('bypassed', Boolean); this.soloBand = null; this.save();
  }
  saveUserPreset(raw) {
    const name = raw.trim(); if (!name || EQ_PRESETS.some((p) => p.name.toLowerCase() === name.toLowerCase())) return false;
    this.userPresets = this.userPresets.filter((p) => p.name.toLowerCase() !== name.toLowerCase());
    this.userPresets.push({ name, gains: [...this.gains], freqs: [...this.freqs], q: [...this.q], types: [...this.types], slopes: [...this.slopes], bypassed: [...this.bypassed] }); this.presetName = name; this.save(); return true;
  }
  setType(i, type) { if (!BAND_TYPES.includes(type) || this.types[i] === type) return; this.types[i] = type; this.presetName = null; this.save(); }
  setSlope(i, value) { const n = [12,24,36,48].includes(Number(value)) ? Number(value) : 12; if (this.slopes[i] === n) return; this.slopes[i] = n; this.presetName = null; this.save(); }
  setBypass(i, value) { if (this.bypassed[i] === !!value) return; this.bypassed[i] = !!value; this.presetName = null; this.save(); }
  copyBand(i) {
    if (!Number.isInteger(i) || i < 0 || i >= this.gains.length) return null;
    return { gain: this.gains[i], freq: this.freqs[i], q: this.q[i], type: this.types[i], slope: this.slopes[i], bypassed: this.bypassed[i] };
  }
  pasteBand(i, source) {
    if (!Number.isInteger(i) || i < 0 || i >= this.gains.length || !source || typeof source !== 'object') return false;
    const type = BAND_TYPES.includes(source.type) ? source.type : 'peaking';
    const [lo, hi] = this.freqRange(i);
    this.freqs[i] = clamp(Number(source.freq) || EQ.defaultFreqs[i] || Math.sqrt(lo * hi), lo, hi);
    this.gains[i] = clamp(Math.round((Number(source.gain) || 0) * 2) / 2, -EQ.maxGain, EQ.maxGain);
    this.q[i] = clamp(Number(source.q) || 1, EQ.minQ, EQ.maxQ);
    this.types[i] = type;
    this.slopes[i] = [12, 24, 36, 48].includes(Number(source.slope)) ? Number(source.slope) : 12;
    this.bypassed[i] = !!source.bypassed;
    this.presetName = null;
    this.save();
    return true;
  }
  exportSettingsJSON() {
    return JSON.stringify({ format: 'playlist-player-eq', version: 1, enabled: this.enabled, gains: [...this.gains], freqs: [...this.freqs], q: [...this.q], types: [...this.types], slopes: [...this.slopes], bypassed: [...this.bypassed], outputGain: this.outputGain }, null, 2);
  }
  importSettingsJSON(raw) {
    let source;
    try { source = JSON.parse(String(raw)); } catch { return false; }
    if (!source || source.format !== 'playlist-player-eq' || source.version !== 1) return false;
    const keys = ['gains','freqs','q','types','slopes','bypassed'], count = source.gains?.length;
    if (!Number.isInteger(count) || count < 1 || count > EQ.maxBands || keys.some((key) => !Array.isArray(source[key]) || source[key].length !== count)) return false;
    const finite = (values) => values.every((value) => Number.isFinite(Number(value)));
    if (!finite(source.gains) || !finite(source.freqs) || !finite(source.q) || !finite(source.slopes) ||
        source.freqs.some((value, i) => Number(value) < EQ.minF || Number(value) > EQ.maxF || (i > 0 && Number(value) <= Number(source.freqs[i - 1]))) ||
        source.q.some((value) => Number(value) < EQ.minQ || Number(value) > EQ.maxQ) ||
        source.slopes.some((value) => ![12, 24, 36, 48].includes(Number(value))) ||
        source.types.some((value) => !BAND_TYPES.includes(value)) ||
        source.bypassed.some((value) => typeof value !== 'boolean') ||
        !Number.isFinite(Number(source.outputGain))) return false;
    this.gains = source.gains.map((value) => clamp(Number(value), -EQ.maxGain, EQ.maxGain));
    this.freqs = source.freqs.map(Number); this.q = source.q.map(Number);
    this.types = [...source.types]; this.slopes = source.slopes.map(Number); this.bypassed = [...source.bypassed];
    this.enabled = source.enabled !== false; this.outputGain = clamp(Number(source.outputGain), -18, 18);
    this.soloBand = null; this.presetName = null; this.save(); return true;
  }
  setSolo(i) { this.soloBand = this.soloBand === i ? null : i; this.apply(); this.listeners.forEach((fn) => fn()); }
  snapshot() { return { enabled: this.enabled, gains: [...this.gains], freqs: [...this.freqs], q: [...this.q], types: [...this.types], slopes: [...this.slopes], bypassed: [...this.bypassed], outputGain: this.outputGain, soloBand: this.soloBand }; }
  captureAB(slot) {
    if (slot !== 'A' && slot !== 'B') return false;
    this.abSnapshots[slot] = this.snapshot(); this.abActive = slot; this.listeners.forEach((fn) => fn()); return true;
  }
  selectAB(slot) {
    const state = this.abSnapshots[slot]; if (!state || (slot !== 'A' && slot !== 'B')) return false;
    this.enabled = state.enabled; this.gains = [...state.gains]; this.freqs = [...state.freqs]; this.q = [...state.q];
    this.types = [...state.types]; this.slopes = [...(state.slopes || Array(EQ.bands).fill(12))]; this.bypassed = [...state.bypassed]; this.outputGain = state.outputGain; this.soloBand = Number.isInteger(state.soloBand) && state.soloBand >= 0 && state.soloBand < this.gains.length ? state.soloBand : null;
    this.presetName = null; this.save(true); this.abActive = slot; this.listeners.forEach((fn) => fn()); return true;
  }
  deleteUserPreset(name) { this.userPresets = this.userPresets.filter((p) => p.name !== name); if (this.presetName === name) this.presetName = null; this.save(); }
}

/**
 * Detects separated local peaks and dips in a logarithmically sampled response.
 * This is a diagnostic hint, not an automatic EQ correction.
 */
export function findResponseIssues(frequencies, responseDb, { thresholdDb = 3, minOctaves = 0.35, maxIssues = 4 } = {}) {
  const count = Math.min(frequencies?.length || 0, responseDb?.length || 0);
  if (count < 3) return [];
  const candidates = [];
  for (let i = 1; i < count - 1; i++) {
    const value = Number(responseDb[i]);
    if (!Number.isFinite(value) || Math.abs(value) < thresholdDb) continue;
    const before = Number(responseDb[i - 1]), after = Number(responseDb[i + 1]);
    const peak = value > 0 && value >= before && value >= after && (value > before || value > after);
    const dip = value < 0 && value <= before && value <= after && (value < before || value < after);
    if (!peak && !dip) continue;
    const frequency = Number(frequencies[i]);
    if (!Number.isFinite(frequency) || frequency <= 0) continue;
    candidates.push({ index: i, frequency, levelDb: value, kind: peak ? "peak" : "dip", severity: Math.abs(value) });
  }
  candidates.sort((a, b) => b.severity - a.severity);
  const selected = [];
  for (const candidate of candidates) {
    if (selected.some((item) => Math.abs(Math.log2(candidate.frequency / item.frequency)) < minOctaves)) continue;
    selected.push(candidate);
    if (selected.length >= maxIssues) break;
  }
  return selected.sort((a, b) => a.frequency - b.frequency);
}

export const BARS = 96;
// Spectrum bars use a sensitivity-dependent normalized floor; these helpers recover
// calibrated dBFS values and project them either into a standalone meter range or
// onto the EQ response graph's shared signed dB axis.
export const spectrumLevelToDbfs = (level, sensitivityDb = 0) => { const span = 192 + clamp(Number(sensitivityDb) || 0, -24, 24); return clamp(Number(level) * span - span, -192, 0); };
export const spectrumDbfsToMeterHeight = (dbfs, rangeDb = 84) => {
  const range = clamp(Number(rangeDb) || 84, 24, 192);
  return clamp((Number(dbfs) + range) / range, 0, 1);
};
export const spectrumDbfsToResponseY = (dbfs, responseRangeDb = 18, height = 1) => {
  const range = clamp(Number(responseRangeDb) || 18, 6, 24);
  const level = clamp(Number(dbfs) || 0, -range, 0);
  return height / 2 - (level / range) * (height / 2);
};
export const spectrumDbfsToY = (dbfs, rangeDb = 96, height = 1) => {
  const range = clamp(Number(rangeDb) || 96, 24, 192);
  return height - clamp((Number(dbfs) + range) / range, 0, 1) * height;
};
export class SpectrumModel {
  constructor() {
    this.bars = new Float32Array(BARS); this.peaks = new Float32Array(BARS); this.rawBars = new Float32Array(BARS); this.analyser = null; this.buf = null; this.transientAnalyser = null; this.transientBuf = null; this.transientRanges = null; this.sr = 48000;
    this.minFrequency = 20; this.maxFrequency = 20000; this.minDb = -192; this.maxDb = 0;
    this.sensitivityDb = 0; this.smoothing = 0.72; this.peakFall = 0.0035; this.rangeDb = 96; this.resolution = 8192; this.edges = null; this.ranges = null; this.lastUpdateMs = null;
    try { const saved = JSON.parse(localStorage.getItem('spectrum.settings.v1') || 'null'); if (saved) {
      this.sensitivityDb = clamp(Number(saved.sensitivityDb) || 0, -24, 24);
      this.resolution = [2048, 4096, 8192, 16384, 32768].includes(Number(saved.resolution)) ? Number(saved.resolution) : 8192;
      this.smoothing = clamp(Number(saved.smoothing) || 0.72, 0.1, 0.95);
      this.peakFall = clamp(Number(saved.peakFall) || 0.0035, 0.001, 0.02);
      this.rangeDb = clamp(Number(saved.rangeDb) || 96, 24, 192);
    } } catch {}
  }
  attach(analyser, sr, transientAnalyser = null) {
    this.analyser = analyser; this.sr = sr; this.transientAnalyser = transientAnalyser;
    try { if (analyser.fftSize !== this.resolution) analyser.fftSize = this.resolution; } catch {}
    this.buf = new Float32Array(analyser.frequencyBinCount);
    this.transientBuf = transientAnalyser ? new Float32Array(transientAnalyser.frequencyBinCount) : null;
    this.rebuildBands();
  }
  rebuildBands() {
    if (!this.buf?.length) { this.edges = null; this.ranges = null; return; }
    const binHz = this.sr / (2 * this.buf.length), topHz = Math.min(this.maxFrequency, this.sr * 0.49);
    this.edges = new Float64Array(BARS + 1);
    // Keep the public logarithmic frequency edges populated for graph labels,
    // diagnostics and tests; ranges below are independently mapped per FFT.
    for (let i = 0; i <= BARS; i++) {
      this.edges[i] = this.minFrequency * Math.pow(topHz / this.minFrequency, i / BARS) / binHz;
    }
    const makeRanges = (buffer) => {
      if (!buffer?.length) return null;
      const binHz = this.sr / (2 * buffer.length), ranges = new Uint32Array(BARS * 2);
      for (let i = 0; i < BARS; i++) {
        const lo = Math.max(1, Math.floor(this.minFrequency * Math.pow(topHz / this.minFrequency, i / BARS) / binHz));
        const hi = Math.min(buffer.length - 1, Math.max(lo, Math.ceil(this.minFrequency * Math.pow(topHz / this.minFrequency, (i + 1) / BARS) / binHz) - 1));
        ranges[i * 2] = lo; ranges[i * 2 + 1] = hi;
      }
      return ranges;
    };
    this.ranges = makeRanges(this.buf);
    this.transientRanges = makeRanges(this.transientBuf);
  }
  configure(values = {}) {
    if (values.sensitivityDb != null) {
      const nextSensitivity = clamp(Number(values.sensitivityDb), -24, 24);
      if (nextSensitivity !== this.sensitivityDb) {
        const previousSpan = 192 + this.sensitivityDb, nextSpan = 192 + nextSensitivity;
        for (let i = 0; i < BARS; i++) {
          this.bars[i] = clamp((this.bars[i] * previousSpan - previousSpan + nextSpan) / nextSpan, 0, 1);
          this.peaks[i] = clamp((this.peaks[i] * previousSpan - previousSpan + nextSpan) / nextSpan, 0, 1);
        }
      }
      this.sensitivityDb = nextSensitivity;
    }
    if (values.smoothing != null) this.smoothing = clamp(Number(values.smoothing), 0.1, 0.95);
    if (values.peakFall != null) this.peakFall = clamp(Number(values.peakFall), 0.001, 0.02);
    if (values.rangeDb != null) this.rangeDb = clamp(Number(values.rangeDb), 24, 192);
    if (values.resolution != null) {
      const requested = Number(values.resolution);
      this.resolution = [2048, 4096, 8192, 16384, 32768].reduce((best, candidate) => Math.abs(candidate - requested) < Math.abs(best - requested) ? candidate : best, 8192);
      if (this.analyser && this.analyser.fftSize !== this.resolution) {
        try {
          this.analyser.fftSize = this.resolution;
          this.buf = new Float32Array(this.analyser.frequencyBinCount);
          this.rebuildBands();
          this.reset();
        } catch {}
      }
    }
    try { localStorage.setItem('spectrum.settings.v1', JSON.stringify({ sensitivityDb: this.sensitivityDb, smoothing: this.smoothing, peakFall: this.peakFall, rangeDb: this.rangeDb, resolution: this.resolution })); } catch {}
    return { sensitivityDb: this.sensitivityDb, smoothing: this.smoothing, peakFall: this.peakFall, rangeDb: this.rangeDb, resolution: this.resolution };
  }
  reset() { this.bars.fill(0); this.peaks.fill(0); this.rawBars.fill(0); this.lastUpdateMs = null; }
  /** Полный логарифмический спектр 20 Гц–20 кГц в шкале dBFS без искусственного подъёма ВЧ. */
  update(nowMs = null) {
    const timestamp = Number.isFinite(nowMs) ? nowMs : (this.lastUpdateMs == null ? 0 : this.lastUpdateMs + 1000 / 60);
    const elapsedMs = this.lastUpdateMs == null ? 1000 / 60 : clamp(timestamp - this.lastUpdateMs, 0, 100);
    this.lastUpdateMs = timestamp;
    const frameScale = elapsedMs / (1000 / 60);
    const a = this.analyser; if (!a || !this.buf) return this.decay(elapsedMs);
    a.getFloatFrequencyData(this.buf);
    const useTransientWindow = this.resolution >= 16384 && this.transientAnalyser && this.transientBuf;
    if (useTransientWindow) this.transientAnalyser.getFloatFrequencyData(this.transientBuf);
    const retention = Math.pow(this.smoothing, frameScale), attack = 1 - Math.pow(this.smoothing, frameScale * Math.min(4, Math.max(1, this.resolution / 8192))), peakFall = this.peakFall * frameScale;
    const floorDb = this.minDb - this.sensitivityDb, inverseSpan = 1 / (this.maxDb - floorDb);
    // Aggregate each FFT bucket and update its temporal envelope in one pass.
    // Comparisons naturally ignore NaN/-Infinity bins, avoiding a redundant finite check.
    // Adjacent bands remain independent: narrow peaks are never frequency-blurred.
    for (let i = 0; i < BARS; i++) {
      const lo = this.ranges[i * 2], hi = this.ranges[i * 2 + 1];
      let db = -Infinity;
      for (let k = lo; k <= hi; k++) { const value = this.buf[k]; if (value > db) db = value; }
      let level = clamp((db - floorDb) * inverseSpan, 0, 1);
      // A short-window FFT keeps transients responsive while the selected FFT
      // retains fine frequency resolution. The fast path only boosts attacks.
      if (useTransientWindow && this.transientRanges) {
        const fastLo = this.transientRanges[i * 2], fastHi = this.transientRanges[i * 2 + 1];
        let fastDb = -Infinity;
        for (let k = fastLo; k <= fastHi; k++) { const value = this.transientBuf[k]; if (value > fastDb) fastDb = value; }
        const fastLevel = clamp((fastDb - floorDb) * inverseSpan, 0, 1) * 0.82;
        if (fastLevel > level) level = fastLevel;
      }
      this.rawBars[i] = level;
      const current = this.bars[i];
      this.bars[i] = level > current ? current + (level - current) * attack : current * retention + level * (1 - retention);
      if (this.bars[i] >= this.peaks[i]) this.peaks[i] = this.bars[i];
      else this.peaks[i] = Math.max(this.bars[i], this.peaks[i] - peakFall);
    }
  }
  decay(elapsedMs = 1000 / 60) {
    const frameScale = clamp(Number(elapsedMs) / (1000 / 60), 0, 6), retention = Math.pow(this.smoothing, frameScale), peakFall = this.peakFall * frameScale;
    for (let i = 0; i < BARS; i++) { this.bars[i] = this.bars[i] < 0.001 ? 0 : this.bars[i] * retention; this.peaks[i] = Math.max(this.bars[i], this.peaks[i] - peakFall); }
  }
}


/**
 * Estimate inter-sample peaks with windowed-sinc reconstruction.
 * This is a practical 4x/8x meter estimate, not a standards-certified
 * ITU-R BS.1770 measurement or a substitute for a compliant true-peak meter.
 */
const TRUE_PEAK_KERNELS = new Map();
const TRUE_PEAK_PADDED_SAMPLES = new WeakMap();
function truePeakKernel(factor, taps) {
  const key = factor + ':' + taps;
  let kernels = TRUE_PEAK_KERNELS.get(key);
  if (kernels) return kernels;
  const sinc = (value) => Math.abs(value) < 1e-9 ? 1 : Math.sin(Math.PI * value) / (Math.PI * value);
  kernels = Array.from({ length:factor }, (_, step) => {
    const fraction = step / factor, weights = new Float64Array(taps * 2);
    let weightSum = 0, index = 0;
    for (let offset = -taps + 1; offset <= taps; offset++) {
      const distance = fraction - offset, normalized = Math.abs(distance) / taps;
      const weight = normalized >= 1 ? 0 : sinc(distance) * (0.42 + 0.5 * Math.cos(Math.PI * normalized) + 0.08 * Math.cos(2 * Math.PI * normalized));
      weights[index++] = weight; weightSum += weight;
    }
    return { weights, weightSum };
  });
  TRUE_PEAK_KERNELS.set(key, kernels);
  return kernels;
}
export function estimateTruePeak(samples, oversample = 4, radius = 8, samplePeakHint = null) {
  const data = samples || [];
  if (!data.length) return 0;
  const factor = Math.max(2, Math.min(16, Math.floor(Number(oversample) || 4)));
  const taps = Math.max(4, Math.min(12, Math.floor(Number(radius) || 8)));
  const kernels = truePeakKernel(factor, taps);
  // Integer-phase sinc samples are exactly the original samples.
  let peak = Number.isFinite(samplePeakHint) ? Math.max(0, samplePeakHint) : 0;
  let padded = TRUE_PEAK_PADDED_SAMPLES.get(data);
  const paddedLength = data.length + taps * 2 - 1;
  if (!padded || padded.length !== paddedLength) {
    padded = new Float64Array(paddedLength);
    TRUE_PEAK_PADDED_SAMPLES.set(data, padded);
  }
  let samplePeak = peak;
  for (let i = 0; i < data.length; i++) {
    const value = Number.isFinite(data[i]) ? data[i] : 0;
    padded[i + taps - 1] = value;
    if (!Number.isFinite(samplePeakHint)) samplePeak = Math.max(samplePeak, Math.abs(value));
  }
  padded.fill(padded[taps - 1], 0, taps - 1);
  padded.fill(padded[taps + data.length - 2], taps + data.length - 1);
  peak = Math.max(peak, samplePeak);
  for (let i = 0; i < data.length; i++) {
    for (let step = 1; step < factor; step++) {
      const kernel = kernels[step], weights = kernel.weights;
      let weighted = 0;
      for (let offset = 0; offset < weights.length; offset++) weighted += padded[i + offset] * weights[offset];
      const reconstructed = Math.abs(kernel.weightSum) > 1e-9 ? weighted / kernel.weightSum : 0;
      peak = Math.max(peak, Math.abs(reconstructed));
    }
  }
  return peak;
}

export class LevelMeterModel {
  constructor({ holdMs = 450, fallDbPerSecond = 18, oversample = 4 } = {}) {
    this.analysers = []; this.samples = []; this.holdMs = holdMs; this.fallDbPerSecond = fallDbPerSecond;
    this.oversample = Math.max(2, Math.min(16, Math.floor(Number(oversample) || 4))); this.peakHoldDb = -120; this.peakHoldUntil = 0; this.lastUpdate = 0; this.truePeakIntervalMs = 100; this.lastTruePeakUpdate = -Infinity; this.cachedTruePeak = 0;
    this.snapshot = { rmsDb: -120, peakDb: -120, truePeakDb: -120, peakHoldDb: -120, crestDb: 0, leftPeakDb: -120, rightPeakDb: -120 };
  }
  attach(analyserOrChannels) {
    this.analysers = (Array.isArray(analyserOrChannels) ? analyserOrChannels : [analyserOrChannels]).filter(Boolean);
    this.samples = this.analysers.map((analyser) => new Float32Array(analyser.fftSize)); this.reset();
  }
  reset() {
    this.peakHoldDb = -120; this.peakHoldUntil = 0; this.lastUpdate = 0; this.lastTruePeakUpdate = -Infinity; this.cachedTruePeak = 0;
    this.snapshot = { rmsDb: -120, peakDb: -120, truePeakDb: -120, peakHoldDb: -120, crestDb: 0, leftPeakDb: -120, rightPeakDb: -120 };
  }
  update(nowMs = 0) {
    if (!this.analysers.length || !this.samples.length) return this.snapshot;
    const measureTruePeak = !Number.isFinite(this.lastTruePeakUpdate) || nowMs - this.lastTruePeakUpdate >= this.truePeakIntervalMs || nowMs < this.lastTruePeakUpdate;
    let sumSquares = 0, sampleCount = 0, samplePeak = 0, measuredTruePeak = 0; const channelPeaks = [];
    for (let channel = 0; channel < this.analysers.length; channel++) {
      const data = this.samples[channel]; this.analysers[channel].getFloatTimeDomainData(data);
      let channelPeak = 0;
      for (let i = 0; i < data.length; i++) {
        const current = Number.isFinite(data[i]) ? data[i] : 0;
        sumSquares += current * current; sampleCount++; channelPeak = Math.max(channelPeak, Math.abs(current));
      }
      if (measureTruePeak) measuredTruePeak = Math.max(measuredTruePeak, estimateTruePeak(data, this.oversample, 8, channelPeak));
      channelPeaks.push(channelPeak);
      samplePeak = Math.max(samplePeak, channelPeak);
    }
    if (measureTruePeak) { this.cachedTruePeak = Math.max(samplePeak, measuredTruePeak); this.lastTruePeakUpdate = nowMs; }
    const truePeak = Math.max(samplePeak, this.cachedTruePeak);
    const toDb = (value) => value > 0 ? 20 * Math.log10(value) : -120;
    const rmsDb = toDb(Math.sqrt(sumSquares / Math.max(1, sampleCount))), peakDb = toDb(samplePeak), truePeakDb = toDb(truePeak);
    if (truePeakDb >= this.peakHoldDb) { this.peakHoldDb = truePeakDb; this.peakHoldUntil = nowMs + this.holdMs; }
    else if (nowMs > this.peakHoldUntil) { const elapsed = this.lastUpdate ? Math.max(0, nowMs - this.lastUpdate) / 1000 : 0; this.peakHoldDb = Math.max(truePeakDb, this.peakHoldDb - this.fallDbPerSecond * elapsed); }
    this.lastUpdate = nowMs;
    this.snapshot = { rmsDb, peakDb, truePeakDb, peakHoldDb: this.peakHoldDb, crestDb: Math.max(0, peakDb - rmsDb), leftPeakDb: toDb(channelPeaks[0] || 0), rightPeakDb: toDb(channelPeaks[1] || 0) };
    return this.snapshot;
  }
}
