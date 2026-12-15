import assert from 'node:assert/strict';
import { summarizeAppPerformance } from '../renderer/js/performance.js';
import { BARS, EQ, EqualizerModel, SpectrumModel, qToOctaves, octavesToQ, unwrapPhaseRadians, analyzeBandInteraction, findResponseIssues, calculateEqResponseDb, calculateHeadroom, calculateEqPhaseResponseRadians, LevelMeterModel, estimateTruePeak, spectrumLevelToDbfs, spectrumDbfsToY, spectrumDbfsToResponseY, spectrumDbfsToMeterHeight } from '../renderer/js/eq.js';
for (const q of [0.1, 0.25, 0.5, 1, 2, 8, 18]) assert.ok(Math.abs(octavesToQ(qToOctaves(q)) - q) < 1e-8, 'Q and octave bandwidth conversions should be reversible');
assert.ok(qToOctaves(0.5) > qToOctaves(2), 'lower Q should represent a wider filter bandwidth');
const wrappedPhase = unwrapPhaseRadians(Float32Array.from([170, -170, -150].map((v) => v * Math.PI / 180)));
assert.ok(Math.abs(wrappedPhase[1] * 180 / Math.PI - 190) < 1e-4, 'phase unwrap should remove a positive wrap discontinuity');
assert.ok(Math.abs(wrappedPhase[2] * 180 / Math.PI - 210) < 1e-4, 'phase unwrap should preserve continuity across successive bins');
const negativeWrappedPhase = unwrapPhaseRadians(Float32Array.from([-170, 170].map((v) => v * Math.PI / 180)));
assert.ok(Math.abs(negativeWrappedPhase[1] * 180 / Math.PI + 190) < 1e-4, 'phase unwrap should remove a negative wrap discontinuity');

const magnitude = (db) => 10 ** (db / 20);
const interaction = analyzeBandInteraction(
  [Float32Array.of(magnitude(6), magnitude(3)), Float32Array.of(magnitude(-4), magnitude(-2)), Float32Array.of(magnitude(2), magnitude(1))],
  [true, true, true], 0
);
assert.ok(Math.abs(interaction.totalDb[0] - 4) < 1e-4, 'serial EQ bands should sum their dB contributions');
assert.ok(Math.abs(interaction.bandDb[0][0] - 6) < 1e-4 && Math.abs(interaction.bandDb[1][0] + 4) < 1e-4, 'interaction analysis must expose the per-band dB buffers for graph reuse');
assert.ok(Math.abs(interaction.withoutSelectedDb[0] + 2) < 1e-4, 'counterfactual response should remove only the selected active band');
assert.ok(Math.abs(interaction.boostDb[0] - 8) < 1e-4 && Math.abs(interaction.cutDb[0] - 4) < 1e-4, 'interaction analysis should separate boosts and cuts');
assert.ok(Math.abs(interaction.cancellationDb[0] - 4) < 1e-4, 'opposing boost and cut should report their shared cancellation amount');
const bypassedInteraction = analyzeBandInteraction(
  [Float32Array.of(magnitude(6)), Float32Array.of(magnitude(-4))], [false, true], 0
);
assert.ok(Math.abs(bypassedInteraction.totalDb[0] + 4) < 1e-4, 'bypassed bands must not affect total response');
assert.ok(Math.abs(bypassedInteraction.bandDb[0][0] - 6) < 1e-4, 'inactive individual band responses must remain available for the dimmed graph curves');
assert.ok(Math.abs(bypassedInteraction.withoutSelectedDb[0] + 4) < 1e-4, 'bypassed selected band should leave counterfactual response unchanged');
assert.equal(bypassedInteraction.cancellationDb[0], 0, 'inactive bands must not create false interaction warnings');
const issueFrequencies = Float32Array.from({ length: 9 }, (_, i) => 100 * (2 ** (i / 2)));
const responseIssues = findResponseIssues(issueFrequencies, Float32Array.of(0, 1, 5, 1, 0, -1, -4, -1, 0), { thresholdDb: 3, minOctaves: .3 });
assert.equal(responseIssues.length, 2, 'response analysis should detect separated prominent peaks and dips');
assert.equal(responseIssues[0].kind, 'peak', 'positive local maxima should be classified as peaks');
assert.equal(responseIssues[1].kind, 'dip', 'negative local minima should be classified as dips');
assert.equal(findResponseIssues(issueFrequencies, new Float32Array(9), { thresholdDb: 3 }).length, 0, 'flat response should not produce recommendations');


const spectrum = new SpectrumModel();
assert.equal(BARS, 96, 'desktop spectrum should expose a detailed 96-band logarithmic spectrum');
assert.equal(spectrumLevelToDbfs(1, 0), 0, 'full-scale spectrum level should map to 0 dBFS');
assert.equal(spectrumLevelToDbfs(0, 0), -192, 'zero spectrum level should map to the expanded -192 dBFS floor');
assert.equal(spectrumLevelToDbfs(0.5, 9), -100.5, 'spectrum sensitivity must be reversed using its expanded normalization span');
assert.equal(spectrumDbfsToY(0, 24, 120), 0, '0 dBFS must map to the top of the selected spectrum range');
assert.equal(spectrumDbfsToY(-12, 24, 120), 60, 'selected spectrum range midpoint must map to half canvas height');
assert.equal(spectrumDbfsToY(-24, 48, 120), 60, 'independent -48..0 dBFS spectrum range must retain its midpoint regardless of EQ response scale');
assert.equal(spectrumDbfsToY(-48, 48, 120), 120, 'independent spectrum range must reach its own floor without reading the EQ graph scale');
assert.equal(spectrumDbfsToY(-24, 24, 120), 120, 'selected spectrum range floor must map to the bottom edge');
assert.equal(spectrumDbfsToY(-48, 24, 120), 120, 'levels below the selected spectrum range must clamp at its bottom edge');
assert.equal(spectrumDbfsToY(-192, 192, 120), 120, 'the expanded spectrum floor must map to the bottom edge');
assert.equal(spectrumDbfsToY(-96, 192, 120), 60, 'the expanded spectrum midpoint must retain its correct vertical position');
assert.equal(spectrumDbfsToResponseY(0, 18, 120), 60, '0 dBFS must align with the 0 dB EQ response line');
assert.equal(spectrumDbfsToResponseY(-9, 18, 120), 90, '-9 dBFS must occupy the lower half of an ±18 dB EQ viewport');
assert.equal(spectrumDbfsToResponseY(-18, 18, 120), 120, 'the selected negative dBFS range must reach the bottom of the matching EQ viewport');
assert.equal(spectrumDbfsToResponseY(-24, 6, 120), 120, 'dBFS values below the selected EQ scale must clamp at the graph floor');
assert.equal(spectrumDbfsToResponseY(-6, 6, 120), 120, 'changing the EQ vertical scale must update the dBFS graph projection one-to-one');
assert.equal(spectrumDbfsToMeterHeight(0), 1, '0 dBFS must fill the mini/full player spectrum height');
assert.equal(spectrumDbfsToMeterHeight(-48, 96), 0.5, 'the shared player spectrum midpoint must represent -48 dBFS');
assert.equal(spectrumDbfsToMeterHeight(-96, 96), 0, 'the shared player spectrum floor must represent -96 dBFS');
assert.equal(spectrumDbfsToMeterHeight(-108, 96), 0, 'levels below -96 dBFS must clamp rather than inflate player spectrum bars');
assert.equal(spectrumDbfsToMeterHeight(-96, 96), 0, 'playlist-row spectrum must use the same -96..0 dBFS floor as both players');
const analyser = {
  frequencyBinCount: 1024,
  level: -6,
  getFloatFrequencyData(target) { target.fill(this.level); },
};
spectrum.attach(analyser, 48000);
const initialAnalyzerSettings = spectrum.configure({ sensitivityDb: 9, smoothing: 0.55, peakFall: 0.008 });
assert.deepEqual(initialAnalyzerSettings, { sensitivityDb: 9, smoothing: 0.55, peakFall: 0.008, rangeDb: 96, resolution: 8192 }, 'analyzer controls should retain independent settings and preserve the legacy full-scale range and FFT resolution by default');
assert.equal(spectrum.rangeDb, 96, 'the spectrum range should default to the previous full -96..0 dBFS view');
assert.equal(spectrum.resolution, 8192, 'FFT resolution should preserve the existing 8192-sample default');
assert.equal(spectrum.configure({ resolution: 2048 }).resolution, 2048, 'Low analyzer resolution should select a 2048-sample FFT');
assert.equal(spectrum.configure({ resolution: 4096 }).resolution, 4096, 'Medium analyzer resolution should select a 4096-sample FFT');
assert.equal(spectrum.configure({ resolution: 16384 }).resolution, 16384, 'Very high analyzer resolution should select a 16384-sample FFT');
assert.equal(spectrum.configure({ resolution: 32768 }).resolution, 32768, 'Maximum analyzer resolution should select the Web Audio 32768-sample FFT');
assert.equal(spectrum.configure({ resolution: 10000 }).resolution, 8192, 'unsupported FFT sizes should snap to the nearest supported resolution');
spectrum.configure({ resolution:8192 });
const adaptiveAnalyzer = { fftSize:2048, get frequencyBinCount() { return this.fftSize / 2; }, getFloatFrequencyData(target) { target.fill(-12); } };
const adaptiveSpectrum = new SpectrumModel(); adaptiveSpectrum.attach(adaptiveAnalyzer, 48000);
assert.equal(adaptiveAnalyzer.fftSize, 8192, 'attaching a spectrum model should apply its persisted FFT resolution');
adaptiveSpectrum.configure({ resolution:16384 });
assert.equal(adaptiveAnalyzer.fftSize, 16384, 'changing FFT resolution should update the live Web Audio analyser');
assert.equal(adaptiveSpectrum.buf.length, 8192, 'changing FFT resolution should resize the reusable FFT buffer');
adaptiveSpectrum.configure({ resolution:32768 });
assert.equal(adaptiveAnalyzer.fftSize, 32768, 'Maximum resolution must reach the Web Audio analyser maximum');
assert.equal(adaptiveSpectrum.buf.length, 16384, 'Maximum FFT resolution must allocate the full reusable frequency buffer');
assert.equal(adaptiveSpectrum.edges.length, BARS + 1, 'changing FFT resolution should rebuild logarithmic bucket edges');
assert.equal(adaptiveSpectrum.ranges.length, BARS * 2, 'FFT bucket scan bounds should be precomputed for every spectrum bar');
const nonFiniteAnalyzer={frequencyBinCount:1024,getFloatFrequencyData(target){target.fill(-192);target[40]=NaN;target[41]=-9;}};
const nonFiniteSpectrum=new SpectrumModel();nonFiniteSpectrum.attach(nonFiniteAnalyzer,48000);nonFiniteSpectrum.configure({smoothing:.1});nonFiniteSpectrum.update(0);
assert.ok(nonFiniteSpectrum.rawBars.every(Number.isFinite) && Math.max(...nonFiniteSpectrum.rawBars)>0, 'single-pass FFT aggregation must ignore invalid bins without poisoning neighboring bands');
const smoothProbe = new SpectrumModel();
const smoothAnalyzer = { fftSize:32768, get frequencyBinCount() { return this.fftSize / 2; }, getFloatFrequencyData(target) { target.fill(-192); target[500] = 0; } };
smoothProbe.attach(smoothAnalyzer, 48000);
smoothProbe.configure({ resolution:32768, smoothing:0.1 });
smoothProbe.update(0);
const strongestRawBand = smoothProbe.rawBars.indexOf(Math.max(...smoothProbe.rawBars));
assert.ok(smoothProbe.rawBars[strongestRawBand] > smoothProbe.bars[strongestRawBand], 'temporal attack smoothing must remain active without modifying raw FFT samples');
assert.equal(smoothProbe.bars[strongestRawBand - 1], 0, 'neighboring frequency bands must not be blurred into a narrow peak');
assert.equal(smoothProbe.bars[strongestRawBand + 1], 0, 'isolated transients and narrow spectral peaks must retain their frequency localization');
assert.ok(adaptiveSpectrum.ranges.every((value, index) => index % 2 === 0 || value < adaptiveSpectrum.buf.length), 'precomputed FFT bucket bounds should stay inside the reusable FFT buffer');
spectrum.configure({ rangeDb: 42 });
assert.equal(spectrum.rangeDb, 42, 'spectrum dBFS range should be independently configurable');
assert.equal(spectrum.configure({ rangeDb: 192 }).rangeDb, 192, 'spectrum dBFS range should support the expanded -192 dBFS floor');
assert.equal(spectrum.configure({ rangeDb: 240 }).rangeDb, 192, 'spectrum dBFS range should clamp to its supported maximum');
assert.equal(spectrum.configure({ rangeDb: 18 }).rangeDb, 24, 'spectrum dBFS range should clamp to its supported minimum');
spectrum.configure({ rangeDb:96 });
assert.equal(spectrum.sensitivityDb, 9, 'sensitivity should affect the FFT level floor');
const calibratedSpectrum = new SpectrumModel();
const calibratedAnalyser = { frequencyBinCount:1024, level:-6, getFloatFrequencyData(target) { target.fill(this.level); } };
calibratedSpectrum.attach(calibratedAnalyser, 48000);
calibratedSpectrum.configure({ sensitivityDb:9, smoothing:0.1 });
for (let frame = 0; frame < 24; frame++) calibratedSpectrum.update(frame * 1000 / 60);
assert.ok(Math.abs(spectrumLevelToDbfs(calibratedSpectrum.bars[40], calibratedSpectrum.sensitivityDb) + 6) < 0.02, 'sensitivity-expanded spectrum normalization must preserve calibrated dBFS');
const levelBeforeSensitivityChange = spectrumLevelToDbfs(calibratedSpectrum.bars[40], calibratedSpectrum.sensitivityDb);
calibratedSpectrum.configure({ sensitivityDb:-12 });
assert.ok(Math.abs(spectrumLevelToDbfs(calibratedSpectrum.bars[40], calibratedSpectrum.sensitivityDb) - levelBeforeSensitivityChange) < 1e-4, 'changing analyzer sensitivity must preserve the current displayed signal level');
assert.ok(Math.abs(spectrumLevelToDbfs(((-6 + 192 + 9) / 201), 9) + 6) < 1e-9, 'sensitivity-adjusted normalization must still map back to the original calibrated dBFS value');
assert.equal(spectrum.smoothing, 0.55, 'smoothing should configure bar attack and release');
assert.equal(spectrum.peakFall, 0.008, 'peak fall should configure peak marker decay');
spectrum.configure({ sensitivityDb: 0, smoothing: 0.55, peakFall: 0.008 });
for (let i = 0; i < 12; i++) spectrum.update();
assert.ok(spectrum.bars.some((value) => value > 0.1), 'FFT input should produce visible spectrum bars');
assert.ok(Math.max(...spectrum.bars) < 1 && Math.max(...spectrum.bars) > 0.9, '-6 dBFS must remain below clipping and close to the top of the full-scale range');
assert.ok(spectrum.rawBars instanceof Float32Array, 'the analyzer should retain unsmoothed FFT band levels separately from display smoothing');
assert.equal(spectrum.rawBars.length, BARS, 'raw FFT levels must retain all 96 logarithmic display bands');
assert.equal(spectrum.minFrequency, 20, 'spectrum must include the 20 Hz low-frequency edge');
assert.equal(spectrum.maxFrequency, 20000, 'spectrum must include the 20 kHz high-frequency edge');
assert.ok(spectrum.edges[0] <= 20 / (48000 / 2048) && spectrum.edges[BARS] >= 19000 / (48000 / 2048), 'FFT buckets must span the full audible range');
assert.ok(spectrum.peaks.some((value) => value > 0.1), 'peak hold should capture transient bar levels');
const peak = Math.max(...spectrum.peaks);
analyser.level = -120;
spectrum.update();
assert.ok(Math.max(...spectrum.bars) < peak, 'bars should decay when the signal falls');
assert.ok(Math.max(...spectrum.peaks) >= peak - 0.01, 'peak markers should decay slower than live bars');
assert.ok(Math.max(...spectrum.peaks) > Math.max(...spectrum.bars), 'peak markers should remain above the released spectrum bars');
spectrum.configure({ sensitivityDb: 0, smoothing: 0.72, peakFall: 0.0035 });
spectrum.reset();
assert.equal(Math.max(...spectrum.bars), 0, 'reset should clear live bars');
assert.equal(Math.max(...spectrum.peaks), 0, 'reset should clear peak hold');
analyser.level = 0; for (let i = 0; i < 12; i++) spectrum.update();
assert.ok(Math.max(...spectrum.bars) > 0.98, '0 dBFS must map to the top of the analyzer without being clipped by a -6 dB ceiling');
const makeRateModel = () => {
  const model = new SpectrumModel();
  const source = { frequencyBinCount:1024, level:-6, getFloatFrequencyData(target) { target.fill(this.level); } };
  model.attach(source, 48000); model.configure({ sensitivityDb:0, smoothing:0.72, peakFall:0.0035 });
  return { model, source };
};
const sixtyFps = makeRateModel(), oneTwentyFps = makeRateModel();
for (let frame = 0; frame <= 60; frame++) sixtyFps.model.update(frame * 1000 / 60);
for (let frame = 0; frame <= 120; frame++) oneTwentyFps.model.update(frame * 1000 / 120);
assert.ok(Math.abs(sixtyFps.model.bars[40] - oneTwentyFps.model.bars[40]) < 1e-4, 'spectrum attack and release must be frame-rate independent at 60 and 120 Hz');
assert.ok(Math.abs(sixtyFps.model.peaks[40] - oneTwentyFps.model.peaks[40]) < 1e-4, 'spectrum peak hold must be frame-rate independent at 60 and 120 Hz');
sixtyFps.source.level = -120; oneTwentyFps.source.level = -120;
for (let frame = 61; frame <= 120; frame++) sixtyFps.model.update(frame * 1000 / 60);
for (let frame = 121; frame <= 240; frame++) oneTwentyFps.model.update(frame * 1000 / 120);
assert.ok(Math.abs(sixtyFps.model.bars[40] - oneTwentyFps.model.bars[40]) < 1e-4, 'spectrum release must decay at the same rate on different refresh rates');
assert.ok(Math.abs(sixtyFps.model.peaks[40] - oneTwentyFps.model.peaks[40]) < 1e-4, 'peak markers must decay at the same rate on different refresh rates');

const param = (value = 0) => ({ value, calls:0, setTargetAtTime(next) { this.calls++; this.value = next; } });
const makeNode = () => ({
  context: { currentTime: 0 },
  frequency: param(1000), Q: param(1), gain: param(0),
  connect(target) { this.connections ||= []; this.connections.push(target); },
  disconnect(target) { this.connections = target ? (this.connections || []).filter((connection) => connection !== target) : []; },
});
const audioContext = {
  createGain() { return { gain: param(1), connect(target) { this.connections ||= []; this.connections.push(target); }, disconnect(target) { this.connections = target ? (this.connections || []).filter((connection) => connection !== target) : []; } }; },
  createBiquadFilter() { return makeNode(); },
};
const bandPassResponse = calculateEqResponseDb({ enabled: true, gains: [0], freqs: [1000], q: [2], types: ['bandpass'], slopes: [12], bypassed: [false], soloBand: null }, { sampleRate: 48000, points: 2048 });
const bandPassPeak = Math.max(...bandPassResponse.responseDb);
const nearest = (frequency) => { let index = 0, distance = Infinity; for (let i = 0; i < bandPassResponse.frequencies.length; i++) { const next = Math.abs(Math.log(bandPassResponse.frequencies[i] / frequency)); if (next < distance) { distance = next; index = i; } } return bandPassResponse.responseDb[index]; };
assert.ok(bandPassPeak > -0.5 && nearest(100) < -15 && nearest(10000) < -15, 'band-pass response must pass its center frequency and attenuate both sides');
const bandPassPhase = calculateEqPhaseResponseRadians({ enabled: true, gains: [0], freqs: [1000], q: [2], types: ['bandpass'], slopes: [12], bypassed: [false], soloBand: null }, { sampleRate: 48000, points: 256 });
assert.ok([...bandPassPhase.phaseRadians].every(Number.isFinite), 'band-pass phase response must remain finite and unwrapped');

const cutPresetEq = new EqualizerModel();
cutPresetEq.build(audioContext);
const lowCutPoint = cutPresetEq.addBand(80, 3.5, { type:'highpass', slope:24 });
assert.equal(cutPresetEq.types[lowCutPoint], 'highpass', 'Low-cut preset must create a high-pass point');
assert.equal(cutPresetEq.slopes[lowCutPoint], 24, 'Low-cut preset must preserve its default 24 dB/oct knee');
assert.equal(cutPresetEq.gains[lowCutPoint], 3.5, 'Low-cut point must retain editable passband gain');
assert.ok(Math.abs(cutPresetEq.stages[lowCutPoint].wet.gain.value - 10 ** (3.5 / 20)) < 1e-8, 'cut-filter gain must be applied after the high-pass cascade');
const lowCutResponse = calculateEqResponseDb(cutPresetEq, { sampleRate:48000, points:512 });
const passbandIndex = lowCutResponse.frequencies.findIndex((frequency) => frequency >= 1000);
assert.ok(Math.abs(lowCutResponse.responseDb[passbandIndex] - 3.5) < 0.2, 'cut-filter gain must be reflected in the calculated response curve');
cutPresetEq.setBandParams(lowCutPoint, { gain:-2.5, freq:95 });
assert.equal(cutPresetEq.gains[lowCutPoint], -2.5, 'cut-filter gain must remain editable from graph drag and numeric controls');
cutPresetEq.setSlope(lowCutPoint, 48);
assert.equal(cutPresetEq.filterStageCounts[lowCutPoint], 4, 'cut-filter knee control must update the active cascade');
const highCutPoint = cutPresetEq.addBand(12000, -1.5, { type:'lowpass', slope:36 });
assert.equal(cutPresetEq.types[highCutPoint], 'lowpass', 'High-cut preset must create a low-pass point');
assert.equal(cutPresetEq.slopes[highCutPoint], 36, 'High-cut point must retain its selected knee');
assert.equal(cutPresetEq.gains[highCutPoint], -1.5, 'High-cut point must retain editable gain');
cutPresetEq.setQ(highCutPoint, 2.5);
assert.equal(cutPresetEq.q[highCutPoint], 2.5, 'High-cut Q must remain editable from the band card');
assert.ok(cutPresetEq.filterChains[highCutPoint].some((node) => Math.abs(node.Q.value - 2.5 * 0.5412) < 1e-8), 'High-cut Q must scale the Butterworth stage resonance');

const eq = new EqualizerModel();
const [input, output] = eq.build(audioContext);
eq.setGain(0, 1.26); assert.equal(eq.gains[0], 1.3, 'EQ gain controls must resolve to 0.1 dB precision');
eq.setGain(0, -1.26); assert.equal(eq.gains[0], -1.3, 'negative EQ gain must use the same symmetric 0.1 dB precision');
eq.setGain(0, 0);
eq.setType(0, 'bandpass'); assert.equal(eq.types[0], 'bandpass', 'band-pass must be a supported editable filter type'); eq.setType(0, 'peaking');
assert.ok(input && output, 'EQ graph should expose an input and output node');
assert.equal(eq.stages.length, EQ.maxBands, 'EQ graph should preallocate independent dry/wet stages for up to sixteen bands');
assert.equal(eq.filterChains.length, EQ.maxBands, 'each available EQ slot should own a four-stage filter chain');
assert.equal(eq.filterInputConnected.slice(0, EQ.bands).every(Boolean), true, 'all configured bands should have an active input path by default');
assert.equal(eq.filterInputConnected.slice(EQ.bands).some(Boolean), false, 'unused custom bands must be disconnected from the audio input, not merely muted at their output');
assert.equal(eq.bandInputs[EQ.bands].connections.includes(eq.filterChains[EQ.bands][0]), false, 'unused custom band filters must not receive audio while their dry path remains connected');
assert.equal(eq.stages[EQ.bands].wet.gain.value, 0, 'unused custom band slots must remain bypassed until a point is created');
assert.ok(eq.slopes.every((s) => s === 12), 'legacy and new EQ states should default to a 12 dB/octave slope');
assert.equal(eq.stages[0].wet.gain.value, 1, 'enabled bands should process the signal by default');
assert.equal(eq.stages[0].dry.gain.value, 0, 'enabled bands should not mix the dry path by default');
assert.equal(eq.filterStageCounts[0], 1, 'a Bell band must process through one active biquad stage');
assert.equal(eq.filterChains[0][0].connections.length, 1, 'the first Bell stage must connect directly to the wet path');
assert.equal(eq.filterChains[0][1].connections?.length || 0, 0, 'unused biquad stages must remain disconnected from the audio graph');
const untouchedBandCalls = eq.filterChains[1][0].frequency.calls;
const editedBandCalls = eq.filterChains[0][0].frequency.calls;
eq.setBandParams(0, { freq:55, gain:2, q:1.2 });
assert.equal(eq.filterChains[1][0].frequency.calls, untouchedBandCalls, 'editing one EQ point must not reschedule unchanged filter parameters on other bands');
assert.ok(eq.filterChains[0][0].frequency.calls > editedBandCalls, 'editing an EQ point must update its own live filter parameters');
eq.setBandParams(0, { freq:32, gain:0, q:1 });
eq.setType(0, 'lowpass'); eq.setSlope(0, 48);
assert.equal(eq.filterStageCounts[0], 4, '48 dB/octave low-pass must activate exactly four cascaded stages');
assert.equal(eq.filterChains[0][0].connections[0], eq.filterChains[0][1], 'active slope stages must be connected in series');
assert.equal(eq.filterChains[0][3].connections[0], eq.stages[0].wet, 'the final active slope stage must feed the wet path');
eq.setSlope(0, 12);
assert.equal(eq.filterStageCounts[0], 1, '12 dB/octave low-pass must return to one active stage');
assert.equal(eq.filterChains[0][1].connections?.length || 0, 0, 'deactivated slope stages must be disconnected');
eq.setType(0, 'peaking');
const dynamicEq = new EqualizerModel();
dynamicEq.build(audioContext);
const addedBand = dynamicEq.addBand(8500, 4.5);
assert.equal(dynamicEq.gains.length, EQ.bands + 1, 'adding a graph point should append a new editable EQ band');
assert.equal(dynamicEq.freqs[addedBand], 8500, 'new point should be placed at the requested frequency');
assert.equal(dynamicEq.gains[addedBand], 4.5, 'new point should preserve the requested gain');
assert.equal(dynamicEq.types[addedBand], 'peaking', 'new points should default to a neutral Bell filter');
assert.equal(dynamicEq.stages[addedBand].wet.gain.value, 1, 'newly created points must immediately enter the live audio chain');
assert.ok(dynamicEq.freqs.every((value, index, values) => index === 0 || value > values[index - 1]), 'custom points must remain sorted by frequency');
assert.ok(Math.max(...calculateEqResponseDb(dynamicEq, { sampleRate:48000, points:512 }).responseDb) > 4, 'new custom bands must participate in the calculated EQ response');
assert.equal(dynamicEq.removeBand(addedBand), true, 'selected custom points should be removable');
assert.equal(dynamicEq.gains.length, EQ.bands, 'removing a custom point should restore the original band count');
assert.equal(dynamicEq.removeBand(0), true, 'any existing point may be removed while at least one band remains');
while (dynamicEq.gains.length < EQ.maxBands) assert.ok(dynamicEq.addBand() >= 0, 'EQ should allow adding points up to its configured limit');
assert.equal(dynamicEq.addBand(), -1, 'EQ must reject points beyond the sixteen-band limit');
assert.equal(dynamicEq.gains.length, EQ.maxBands, 'maximum band count must remain bounded');
assert.equal(dynamicEq.removeBand(0), true, 'custom EQ should support removing a point after reaching maximum capacity');
assert.equal(dynamicEq.gains.length, EQ.maxBands - 1, 'removing a point should free a slot for a future point');

const previousStorage = globalThis.localStorage;
const persistedValues = new Map();
globalThis.localStorage = { getItem(key) { return persistedValues.get(key) || null; }, setItem(key, value) { persistedValues.set(key, value); } };
const persistentEq = new EqualizerModel();
const persistentPoint = persistentEq.addBand(9300, -3.5);
const restoredEq = new EqualizerModel();
assert.equal(restoredEq.gains.length, EQ.bands + 1, 'user-created points must survive application restarts');
assert.equal(restoredEq.freqs[persistentPoint], 9300, 'restored custom point must retain its frequency');
assert.equal(restoredEq.gains[persistentPoint], -3.5, 'restored custom point must retain its gain');
if (previousStorage === undefined) delete globalThis.localStorage; else globalThis.localStorage = previousStorage;

const customPresetEq = new EqualizerModel();
const customPresetIndex = customPresetEq.addBand(9400, 5);
let presetChangeEvents = 0;
customPresetEq.onChange(() => { presetChangeEvents++; });
assert.ok(customPresetEq.saveUserPreset('Custom 9-band'), 'user presets should accept dynamically expanded EQ states');
assert.equal(presetChangeEvents, 1, 'adding a user preset must notify the open EQ view immediately');
customPresetEq.reset();
customPresetEq.applyPreset('Custom 9-band');
assert.equal(customPresetEq.gains.length, EQ.bands + 1, 'loading a user preset must restore its custom band count');
assert.equal(customPresetEq.freqs[customPresetIndex], 9400, 'loading a user preset must restore the custom point frequency');
assert.equal(customPresetEq.gains[customPresetIndex], 5, 'loading a user preset must restore the custom point gain');
customPresetEq.setGain(customPresetIndex, -2.5);
customPresetEq.setFreq(customPresetIndex, 8700);
const beforeOverwriteEvents = presetChangeEvents;
assert.ok(customPresetEq.saveUserPreset('Custom 9-band'), 'saving an existing user preset name should overwrite it with the current EQ state');
assert.equal(presetChangeEvents, beforeOverwriteEvents + 1, 'overwriting a user preset must notify the open EQ view');

assert.equal(customPresetEq.userPresets.filter((preset) => preset.name === 'Custom 9-band').length, 1, 'overwriting a user preset must not create duplicate entries');
customPresetEq.reset();
customPresetEq.applyPreset('Custom 9-band');
assert.equal(customPresetEq.gains[customPresetIndex], -2.5, 'overwritten user presets must persist edited gain values');
assert.equal(customPresetEq.freqs[customPresetIndex], 8700, 'overwritten user presets must persist edited frequency values');

const beforeDeleteEvents = presetChangeEvents;
customPresetEq.deleteUserPreset('Custom 9-band');
assert.equal(presetChangeEvents, beforeDeleteEvents + 1, 'deleting a user preset must notify the open EQ view immediately');
assert.equal(customPresetEq.userPresets.some((preset) => preset.name === 'Custom 9-band'), false, 'deleted user presets must be removed from the model');

const headroomEq = new EqualizerModel();
headroomEq.build(audioContext);
headroomEq.setGain(2, 6);
assert.equal(headroomEq.headroom.autoGainDb, 0, 'the live EQ model must never apply automatic gain compensation');
assert.ok(headroomEq.headroom.clippingRiskDb >= 6.9, 'the live EQ model must report the real peak risk of a positive Bell boost');
assert.ok(Math.abs(headroomEq.pre.gain.value - 1) < 1e-6, 'a positive Bell boost must not automatically attenuate the entire signal');
headroomEq.setOutputGain(3);
assert.ok(Math.abs(20 * Math.log10(headroomEq.pre.gain.value) - 3) < 1e-5, 'only the user-controlled output gain may change the final EQ level');
headroomEq.setBypass(2, true);
assert.equal(headroomEq.headroom.autoGainDb, 0, 'bypassing the only boosted band must clear the diagnostic headroom estimate');
eq.setBypass(0, true);
assert.equal(eq.stages[0].wet.gain.value, 0, 'band bypass should mute its processed path');
assert.equal(eq.stages[0].dry.gain.value, 1, 'band bypass should preserve the original signal');
assert.equal(eq.filterInputConnected[0], false, 'bypassed bands must be disconnected from their filter input to avoid unnecessary DSP');
assert.equal(eq.bandInputs[0].connections.includes(eq.filterChains[0][0]), false, 'bypassed filters must not receive audio while the dry route remains intact');
eq.setBypass(0, false);
assert.equal(eq.filterInputConnected[0], true, 'reenabling a band must reconnect its filter input');
eq.setGain(1, 7.5); eq.setFreq(1, 180); eq.setQ(1, 2.4); eq.setType(1, 'notch'); eq.setSlope(1, 24); eq.setBypass(1, true);
const copiedBand = eq.copyBand(1);
assert.deepEqual(copiedBand, { gain: 7.5, freq: 180, q: 2.4, type: 'notch', slope: 24, bypassed: true }, 'copy should capture every editable parameter of a band');
assert.equal(eq.pasteBand(5, copiedBand), true, 'paste should apply a copied band to another slot');
const pastedBand = eq.copyBand(5);
const { freq: pastedFrequency, ...pastedParameters } = pastedBand;
const { freq: sourceFrequency, ...sourceParameters } = copiedBand;
assert.deepEqual(pastedParameters, sourceParameters, 'paste should reproduce gain, Q, filter type, slope and bypass state');
assert.equal(pastedFrequency, eq.freqRange(5)[0], 'paste should clamp frequency to the destination band range');
assert.equal(eq.pasteBand(8, copiedBand), false, 'paste should reject an out-of-range destination band');
assert.equal(eq.copyBand(-1), null, 'copy should reject an out-of-range source band');
eq.setBypass(1, false); eq.setType(1, 'peaking'); eq.setSlope(1, 12); eq.setQ(0, 1);
for (const [slope, expectedQ] of [[12,[0.7071]],[24,[0.5412,1.3065]],[36,[0.5176,0.7071,1.9319]],[48,[0.5098,0.6013,0.8999,2.5629]]]) {
  eq.setType(0, 'lowpass'); eq.setSlope(0, slope);
  const chain = eq.filterChains[0];
  assert.equal(chain.length, 4, 'LP/HP filters must use a four-stage-capable cascade');
  assert.equal(chain.filter((node) => node.type === 'lowpass').length, slope / 12, 'each slope must activate the correct number of low-pass sections');
  assert.deepEqual(chain.slice(0, slope / 12).map((node) => node.Q.value), expectedQ, 'each slope must use Butterworth section Q values at the neutral Q setting');
}
eq.setQ(0, 2.0);
assert.deepEqual(eq.filterChains[0].slice(0, 4).map((node) => node.Q.value), [1.0196,1.2026,1.7998,5.1258], 'cut filter Q must scale each cascade section to control the resonance knee');
eq.setQ(0, 1);
eq.setType(0, 'highpass'); eq.setSlope(0, 36);
assert.equal(eq.filterChains[0].filter((node) => node.type === 'highpass').length, 3, 'high-pass 36 dB/oct must cascade three sections');
eq.setType(0, 'peaking');
assert.equal(eq.filterChains[0].filter((node) => node.type === 'peaking').length, 4, 'non-slope filters should use one active EQ section and neutral remaining sections');
eq.setGain(2, 4); eq.setSolo(5); eq.captureAB('A');
eq.setGain(2, -5); assert.equal(eq.abActive, null, 'editing after a snapshot should mark the current curve as modified'); eq.captureAB('B');
assert.equal(eq.selectAB('A'), true, 'A/B should restore the saved A state');
assert.equal(eq.gains[2], 4, 'A/B restore should bring back the full EQ curve');
assert.equal(eq.slopes[0], 36, 'A/B snapshots must include filter slope settings');
assert.equal(eq.soloBand, 5, 'A/B snapshots must preserve the auditioned solo band');
assert.equal(eq.selectAB('B'), true, 'A/B should restore the saved B state');
assert.equal(eq.gains[2], -5, 'B snapshot should remain independent of A');
assert.equal(eq.soloBand, 5, 'B snapshot must restore its captured solo audition state independently of A');
eq.setSolo(3);
assert.equal(eq.nodes[3].type, 'bandpass', 'solo should audition the selected frequency range using a band-pass filter');
assert.equal(eq.filterInputConnected[3], true, 'solo must keep the selected band connected to the audio input');
assert.equal(eq.filterInputConnected[2], false, 'solo must disconnect every non-selected filter input while preserving their dry routes');
assert.equal(eq.stages[3].wet.gain.value, 1, 'solo should keep the selected band active');
assert.equal(eq.stages[3].dry.gain.value, 0, 'solo should not mix a dry signal into the selected band');
assert.equal(eq.stages[2].wet.gain.value, 0, 'solo should mute processing in all other bands');
assert.equal(eq.stages[2].dry.gain.value, 1, 'solo should pass other bands transparently');
eq.setSolo(3);
assert.equal(eq.soloBand, null, 'pressing solo again should clear solo mode');
assert.equal(eq.filterInputConnected[2], true, 'clearing solo must reconnect the other active band filters');
assert.equal(eq.nodes[3].type, 'peaking', 'clearing solo should restore the configured filter type');
assert.equal(eq.stages[2].wet.gain.value, 1, 'clearing solo should restore all active bands');
const resetEq = new EqualizerModel();
resetEq.setEnabled(false); resetEq.setGain(0, 9); resetEq.setFreq(0, 45); resetEq.setType(0, 'lowpass'); resetEq.setSlope(0, 48); resetEq.setBypass(0, true); resetEq.setOutputGain(6);
resetEq.reset();
assert.equal(resetEq.enabled, false, 'reset should preserve the explicit master enable toggle');
assert.ok(resetEq.gains.every((v) => v === 0), 'reset should flatten every EQ band');
assert.deepEqual(resetEq.freqs, EQ.defaultFreqs, 'reset should restore default band frequencies');
assert.ok(resetEq.types.every((v) => v === 'peaking'), 'reset should restore peaking filters');
assert.ok(resetEq.slopes.every((v) => v === 12), 'reset should restore default filter slopes');
assert.ok(resetEq.bypassed.every((v) => !v), 'reset should clear per-band bypass');
assert.equal(resetEq.outputGain, 0, 'reset should clear output gain');
assert.equal(resetEq.soloBand, null, 'reset should clear solo mode');
assert.equal(resetEq.presetName, 'Плоский', 'reset should select the flat preset');

const bandReset = new EqualizerModel();
bandReset.setGain(2, 5); bandReset.setGain(6, -4);
bandReset.setGain(4, 8); bandReset.setFreq(4, 1800); bandReset.setQ(4, 3.2);
bandReset.setType(4, 'notch'); bandReset.setSlope(4, 48); bandReset.setBypass(4, true); bandReset.setSolo(7);
assert.equal(bandReset.resetBand(4), true, 'resetBand should reset a valid band');
assert.equal(bandReset.soloBand, 7, 'resetting a different band must preserve the active solo band');
assert.equal(bandReset.gains[4], 0, 'band reset should clear gain');
assert.equal(bandReset.freqs[4], EQ.defaultFreqs[4], 'band reset should restore default frequency when the neighbors allow it');
assert.equal(bandReset.q[4], 1, 'band reset should restore Q');
assert.equal(bandReset.types[4], 'peaking', 'band reset should restore Bell filter');
assert.equal(bandReset.slopes[4], 12, 'band reset should restore default slope');
assert.equal(bandReset.bypassed[4], false, 'band reset should clear bypass');
assert.equal(bandReset.resetBand(99), false, 'invalid band index should be rejected');
bandReset.setSolo(4); assert.equal(bandReset.resetBand(4), true, 'a soloed band should still be resettable');
assert.equal(bandReset.soloBand, null, 'resetting the soloed band must clear its solo state');
assert.equal(bandReset.gains[2], 5, 'resetting one band must leave another boosted band unchanged');
assert.equal(bandReset.gains[6], -4, 'resetting one band must leave another cut band unchanged');


const flatState = { enabled:true, gains:Array(EQ.bands).fill(0), freqs:[...EQ.defaultFreqs], q:Array(EQ.bands).fill(1), types:Array(EQ.bands).fill('peaking'), slopes:Array(EQ.bands).fill(12), bypassed:Array(EQ.bands).fill(false), soloBand:null };
const flatResponse = calculateEqResponseDb(flatState, { sampleRate:48000, points:2048 });
assert.ok(Math.max(...flatResponse.responseDb.map(Math.abs)) < 1e-4, 'flat EQ response should remain at 0 dB');
const boostedState = { ...flatState, gains:[0,0,6,0,0,0,0,0] };
const boostedResponse = calculateEqResponseDb(boostedState, { sampleRate:48000, points:2048 });
const flatPhase = calculateEqPhaseResponseRadians(flatState, { sampleRate:48000, points:512 });
assert.ok(Math.max(...flatPhase.phaseRadians.map(Math.abs)) < 1e-5, 'flat EQ must have a zero-degree phase response');
const boostedPhase = calculateEqPhaseResponseRadians(boostedState, { sampleRate:48000, points:512 });
assert.ok(boostedPhase.phaseRadians.some((value) => Math.abs(value) > 0.01), 'minimum-phase Bell boost must expose its frequency-dependent phase shift');
const bypassedPhase = calculateEqPhaseResponseRadians({ ...boostedState, bypassed:[false,false,true,false,false,false,false,false] }, { sampleRate:48000, points:512 });
assert.ok(Math.max(...bypassedPhase.phaseRadians.map(Math.abs)) < 1e-5, 'bypassed EQ bands must not affect phase analysis');
assert.ok(Math.abs(boostedPhase.frequencies[0] - boostedResponse.frequencies[0]) < 1e-5 && Math.abs(boostedPhase.frequencies.at(-1) - boostedResponse.frequencies.at(-1)) < 1e-3, 'phase and magnitude analysis must share the same frequency range');

assert.ok(Math.max(...boostedResponse.responseDb) > 5.8, 'peaking band response should reflect its real positive gain');
const bypassedResponse = calculateEqResponseDb({ ...boostedState, bypassed:[false,false,true,false,false,false,false,false] }, { sampleRate:48000 });
assert.ok(Math.max(...bypassedResponse.responseDb.map(Math.abs)) < 1e-4, 'BYP must remove the band from headroom calculation');
const soloResponse = calculateEqResponseDb({ ...boostedState, soloBand:1 }, { sampleRate:48000 });
assert.ok(Math.max(...soloResponse.responseDb) < 1e-4, 'Solo must analyze only the selected band rather than all boosts');
const disabledResponse = calculateEqResponseDb({ ...boostedState, enabled:false }, { sampleRate:48000 });
assert.ok(Math.max(...disabledResponse.responseDb.map(Math.abs)) < 1e-4, 'disabled master EQ must have a flat response for headroom');
const flatHeadroom = calculateHeadroom(Float32Array.of(0,0,0), 0);
assert.equal(flatHeadroom.autoGainDb, 0, 'flat EQ must not attenuate the entire signal merely to reserve headroom');
assert.equal(flatHeadroom.outputPeakDb, 0, 'flat EQ should preserve unity output level');
const safeHeadroom = calculateHeadroom(Float32Array.from([0,6,2]), 0);
assert.equal(safeHeadroom.autoGainDb, 0, 'headroom analysis must not calculate an applied automatic gain change');
assert.ok(Math.abs(safeHeadroom.outputPeakDb - 6) < 1e-6 && Math.abs(safeHeadroom.clippingRiskDb - 7) < 1e-6 && Math.abs(safeHeadroom.recommendedOutputGainDb + 7) < 1e-6, 'headroom analysis must report the real peak and a manual gain recommendation');
const unsafeHeadroom = calculateHeadroom(Float32Array.from([0,6,2]), 6);
assert.ok(Math.abs(unsafeHeadroom.outputPeakDb - 12) < 1e-6 && Math.abs(unsafeHeadroom.clippingRiskDb - 13) < 1e-6 && Math.abs(unsafeHeadroom.recommendedOutputGainDb + 7) < 1e-6, 'manual output gain must be included in the real output peak and headroom recommendation');
const cutHeadroom = calculateHeadroom(Float32Array.from([-6,-3,-4]), 2);
assert.ok(cutHeadroom.autoGainDb === 0 && cutHeadroom.clippingRiskDb === 0, 'a purely attenuating curve should not receive additional automatic gain');

console.log('Spectrum and parametric EQ tests passed.');


const peakTone = Float32Array.from({ length: 256 }, (_, i) => Math.sin(2 * Math.PI * 0.4375 * i + 0.31));
const peakToneSamplePeak = Math.max(...peakTone.map(Math.abs));
const peakToneInterpolated = estimateTruePeak(peakTone, 8);
assert.ok(peakToneInterpolated >= peakToneSamplePeak, 'band-limited inter-sample reconstruction must never under-report the sample peak');
assert.ok(peakToneInterpolated > peakToneSamplePeak + 0.005, 'high-frequency test tone should expose an inter-sample peak missed by sample-peak metering');
assert.ok(Math.abs(estimateTruePeak(new Float32Array(32).fill(0.375), 4) - 0.375) < 1e-5, 'windowed-sinc reconstruction must preserve a constant signal');
assert.equal(estimateTruePeak(new Float32Array(0), 4), 0, 'empty buffers should produce a zero linear peak');
assert.ok(estimateTruePeak(Float32Array.from([0, 0.5, 0, -0.5, 0]), 4) >= 0.5, 'transient reconstruction must retain the original sample peak');
const referenceTruePeak = (samples, factor = 4, taps = 8) => {
  const sinc = (value) => Math.abs(value) < 1e-9 ? 1 : Math.sin(Math.PI * value) / (Math.PI * value);
  let peak = 0;
  for (let i = 0; i < samples.length; i++) for (let step = 0; step < factor; step++) {
    const fraction = step / factor; let weighted = 0, weightSum = 0;
    for (let offset = -taps + 1; offset <= taps; offset++) {
      const distance = fraction - offset, normalized = Math.abs(distance) / taps;
      const weight = normalized >= 1 ? 0 : sinc(distance) * (0.42 + 0.5 * Math.cos(Math.PI * normalized) + 0.08 * Math.cos(2 * Math.PI * normalized));
      const sample = samples[Math.max(0, Math.min(samples.length - 1, i + offset))] || 0;
      weighted += sample * weight; weightSum += weight;
    }
    peak = Math.max(peak, Math.abs(weighted / weightSum));
  }
  return peak;
};
for (const length of [17, 128, 1024]) {
  const samples = Float32Array.from({ length }, (_, i) => Math.sin(i * 0.371) * Math.cos(i * 0.071) * (i % 13 === 0 ? 1 : 0.73));
  const reference = referenceTruePeak(samples, 4, 8);
  assert.ok(Math.abs(estimateTruePeak(samples, 4, 8) - reference) < 1e-6, 'optimized sinc reconstruction must preserve the previous bounded-edge true-peak result');
  const hinted = Math.max(...samples.map(Math.abs));
  assert.ok(Math.abs(estimateTruePeak(samples, 4, 8, hinted) - reference) < 1e-6, 'meter-provided sample peak hint must not alter true-peak accuracy');
}
const nonFinitePeak = estimateTruePeak(Float32Array.from([0, NaN, 0.4, Infinity, -0.2]), 4);
assert.ok(Number.isFinite(nonFinitePeak) && nonFinitePeak >= 0.4, 'true-peak reconstruction must safely sanitize non-finite samples');

const levelMeter = new LevelMeterModel({ holdMs: 400, fallDbPerSecond: 20, oversample: 4 });
const levelSamples = new Float32Array(16);
levelSamples.fill(0.25);
const levelAnalyser = { fftSize: levelSamples.length, getFloatTimeDomainData(target) { target.set(levelSamples); } };
levelMeter.attach(levelAnalyser);
const levelSnapshot = levelMeter.update(100);
assert.ok(Math.abs(levelSnapshot.rmsDb - 20 * Math.log10(0.25)) < 1e-4, 'level meter RMS must be calculated from actual time-domain samples');
assert.ok(Math.abs(levelSnapshot.peakDb - 20 * Math.log10(0.25)) < 1e-4, 'sample peak must reflect the actual waveform maximum');
assert.ok(Math.abs(levelSnapshot.truePeakDb - levelSnapshot.peakDb) < 1e-4, 'a constant waveform must not invent inter-sample overs');
levelSamples.fill(0.8);
const louder = levelMeter.update(200);
assert.ok(louder.truePeakDb > levelSnapshot.truePeakDb, 'true-peak estimate must follow a louder signal');
assert.equal(louder.peakHoldDb, louder.truePeakDb, 'peak hold must capture a new maximum');
levelSamples.fill(0.01);
const released = levelMeter.update(800);
assert.ok(released.peakHoldDb < louder.peakHoldDb, 'peak hold must decay after its hold interval');
assert.ok(released.peakHoldDb >= released.truePeakDb, 'peak hold must never fall below the current true-peak estimate');
levelMeter.reset();
assert.equal(levelMeter.snapshot.peakHoldDb, -120, 'reset must clear peak hold and meter readings');
const transientMeter = new LevelMeterModel();
const transientSamples = new Float32Array([0, .2, .8, .2, 0, -.2, -.8, -.2]);
transientMeter.attach({ fftSize: transientSamples.length, getFloatTimeDomainData(target) { target.set(transientSamples); } });
const transient = transientMeter.update(10);
assert.ok(transient.truePeakDb >= transient.peakDb, 'oversampled true peak must not be lower than sample peak');
const cadenceMeter = new LevelMeterModel();
const cadenceSamples = new Float32Array(32).fill(0.35);
cadenceMeter.attach({ fftSize:cadenceSamples.length, getFloatTimeDomainData(target) { target.set(cadenceSamples); } });
cadenceMeter.update(0);
assert.equal(cadenceMeter.lastTruePeakUpdate, 0, 'true-peak analysis must run on the first meter sample');
cadenceMeter.update(50);
assert.equal(cadenceMeter.lastTruePeakUpdate, 0, 'true-peak reconstruction must be rate-limited independently from responsive sample peak and RMS meters');
cadenceMeter.update(100);
assert.equal(cadenceMeter.lastTruePeakUpdate, 100, 'true-peak reconstruction must refresh after its 100 ms analysis interval');
assert.ok(Math.abs(cadenceMeter.snapshot.rmsDb - 20 * Math.log10(0.35)) < 1e-4, 'rate-limited true-peak analysis must not reduce the per-frame RMS meter accuracy');

const antiPhaseLeft = new Float32Array([0.25, -0.25, 0.5, -0.5, 0.25, -0.25, 0.5, -0.5]);
const antiPhaseRight = Float32Array.from(antiPhaseLeft, (value) => -value);
const stereoMeter = new LevelMeterModel();
stereoMeter.attach([0, 1].map((channel) => ({ fftSize: antiPhaseLeft.length, getFloatTimeDomainData(target) { target.set(channel ? antiPhaseRight : antiPhaseLeft); } })));
const stereoSnapshot = stereoMeter.update(50);
assert.ok(Math.abs(stereoSnapshot.rmsDb - 20 * Math.log10(Math.sqrt((0.25 ** 2 + 0.25 ** 2 + 0.5 ** 2 + 0.5 ** 2) / 4))) < 1e-4, 'stereo RMS must aggregate channel energy without phase cancellation');
assert.ok(Math.abs(stereoSnapshot.leftPeakDb - stereoSnapshot.rightPeakDb) < 1e-6, 'stereo meter must expose independent left and right channel peaks');
assert.ok(Math.abs(stereoSnapshot.peakDb - 20 * Math.log10(0.5)) < 1e-4, 'anti-phase stereo must retain the real per-channel peak instead of cancelling to silence');

for (const q of [0.1, 0.25, 0.5, 1, 2, 8, 18]) { const octaves = qToOctaves(q); assert.ok(Math.abs(octavesToQ(octaves) - q) < 1e-8, 'Q-to-octave bandwidth conversion must be reversible across the supported range'); }

const allpassState = { enabled:true, gains:[0], freqs:[1000], q:[0.707], types:['allpass'], slopes:[12], bypassed:[false], soloBand:null };
const allpassMagnitude = calculateEqResponseDb(allpassState, { sampleRate:48000, points:512 });
assert.ok(Math.max(...allpassMagnitude.responseDb.map(Math.abs)) < 1e-3, 'All-pass must preserve a flat 0 dB magnitude response across the spectrum');
const allpassPhase = calculateEqPhaseResponseRadians(allpassState, { sampleRate:48000, points:512 });
assert.ok(Math.max(...allpassPhase.phaseRadians) - Math.min(...allpassPhase.phaseRadians) > 1, 'All-pass must introduce a non-flat phase response');
const fastTransient = new SpectrumModel();
const highBins = new Float32Array(16384).fill(-100);
const fastBins = new Float32Array(1024).fill(-100);
const highAnalyzer = { fftSize:32768, get frequencyBinCount(){ return this.fftSize/2; }, getFloatFrequencyData(target){ target.set(highBins); } };
const fastAnalyzer = { fftSize:2048, get frequencyBinCount(){ return this.fftSize/2; }, getFloatFrequencyData(target){ target.set(fastBins); } };
fastTransient.resolution = 32768; fastTransient.smoothing = 0.9; fastTransient.attach(highAnalyzer, 48000, fastAnalyzer);
const centerBand = 50, fastRange = fastTransient.transientRanges;
fastBins[Math.floor((fastRange[centerBand*2]+fastRange[centerBand*2+1])/2)] = -24;
fastTransient.update(0);
assert.ok(fastTransient.bars[centerBand] > 0.2, 'short-window analyzer should preserve fast attacks with 32768-point frequency analysis');
assert.equal(fastTransient.buf.length, 16384, 'selected 32768-point FFT must retain full frequency resolution');
assert.equal(fastTransient.transientBuf.length, 1024, 'transient analysis must use an independent 2048-point window');
let lowResolutionTransientReads = 0;
const lowResolutionAnalyzer = { fftSize:8192, frequencyBinCount:4096, getFloatFrequencyData(target){ target.fill(-100); } };
const lowResolutionFastAnalyzer = { fftSize:4096, frequencyBinCount:2048, getFloatFrequencyData(){ lowResolutionTransientReads++; } };
const lowResolutionSpectrum = new SpectrumModel();
lowResolutionSpectrum.resolution = 8192; lowResolutionSpectrum.attach(lowResolutionAnalyzer, 48000, lowResolutionFastAnalyzer);
lowResolutionSpectrum.update(0);
assert.equal(lowResolutionTransientReads, 0, 'short-window FFT must stay idle below very-high resolution to avoid unnecessary analyzer work');

const perfSnapshot = summarizeAppPerformance({
  frameIntervals:[16,16,17,33,60], longTasks:[52,81], timerDrifts:[2,8,14,30],
  scrollIntervals:[16,17,34], operationTimings:{ libraryRender:[3,7,9], fullPlayerFirstPaint:[21,30] },
  elapsedMs:15000, memory:{ usedJSHeapSize:64*1048576, jsHeapSizeLimit:512*1048576 },
  domNodes:1200, resourceCount:88, animationCount:3
});
assert.equal(perfSnapshot.fps, 35.2);
assert.equal(perfSnapshot.framesOver20Ms, 2);
assert.equal(perfSnapshot.framesOver50Ms, 1);
assert.equal(perfSnapshot.longTaskCount, 2);
assert.equal(perfSnapshot.longTaskMaxMs, 81);
assert.equal(perfSnapshot.timerDriftP95Ms, 30);
assert.equal(perfSnapshot.scrollEvents, 3);
assert.equal(perfSnapshot.operations.libraryRender.p95Ms, 9);
assert.equal(perfSnapshot.memory.usedMB, 64);
assert.equal(perfSnapshot.domNodes, 1200);
assert.equal(perfSnapshot.frameP50Ms, 17);
assert.equal(perfSnapshot.frameJankPercent, 40);
const stagedPerformance = summarizeAppPerformance({ frameIntervals:[16,40], diagnosticStages:{ automaticScroll:{ elapsedMs:5000, frameIntervals:[16,40], longTasks:[55], scrollIntervals:[16,32], operationTimings:{libraryRender:[30,90]} } }, layoutShifts:[.02,.03], scrollTargets:[{label:'document',maxScroll:1200}] });
assert.equal(stagedPerformance.diagnosticStages.automaticScroll.framesOver20Ms, 1);
assert.equal(stagedPerformance.diagnosticStages.automaticScroll.operations.libraryRender.p95Ms, 90);
assert.equal(stagedPerformance.layoutShiftCount, 2);
assert.equal(stagedPerformance.scrollTargets[0].maxScroll, 1200);
const detailed = summarizeAppPerformance({ domLayout:{nodes:10000,visibleNodes:450,durationMs:42}, imageDecode:{total:30,loaded:25,pending:5,failed:0,decodeMs:12}, probeErrors:[{name:'test',message:'expected'}] });
assert.equal(detailed.domLayout.nodes, 10000);
assert.equal(detailed.imageDecode.loaded, 25);
assert.equal(detailed.probeErrors[0].name, 'test');
const interactiveReport = summarizeAppPerformance({ interactionSweep:{tabs:{found:4,visited:4,restored:true},details:{found:6,toggled:6},fields:{found:12,focused:12},errors:[],elapsedMs:82}, eqResponse:{syntheticFramesPerSecond:12000,measurementKind:'unpaced-synthetic-aggregation'} });
assert.equal(interactiveReport.interactionSweep.tabs.visited, 4, 'full diagnostics must retain safe tab interaction results');
assert.equal(interactiveReport.interactionSweep.fields.focused, 12, 'full diagnostics must retain field focus coverage');
assert.equal(interactiveReport.eqResponse.measurementKind, 'unpaced-synthetic-aggregation', 'synthetic FFT throughput must not be reported as real-time analyzer FPS');
const eqReport = summarizeAppPerformance({ eqResponse:{iterations:4,bands:16,points:2048,elapsedMs:32} });
assert.equal(eqReport.eqResponse.bands, 16);
assert.ok(Number.isFinite(Date.parse(stagedPerformance.measuredAt)), 'diagnostic report must include its timestamp');

const dragEq = new EqualizerModel();
dragEq.build(audioContext);
let dragEvents = 0, dragApplies = 0;
dragEq.onChange(() => { dragEvents++; });
const originalDragApply = dragEq.apply.bind(dragEq);
dragEq.apply = () => { dragApplies++; originalDragApply(); };
assert.equal(dragEq.setBandParams(5, { freq: 2400, gain: 3.4, q: 1.8 }), true, 'a drag update should atomically accept frequency, gain and Q');
assert.equal(dragEq.freqs[5], 2400, 'atomic drag should update frequency');
assert.equal(dragEq.gains[5], 3.4, 'atomic drag should update gain at 0.1 dB precision');
assert.equal(dragEq.q[5], 1.8, 'atomic drag should update Q');
assert.equal(dragEvents, 1, 'one pointer-frame update must emit one model change event');
assert.equal(dragApplies, 1, 'one pointer-frame update must apply the audio chain only once');
assert.equal(dragEq.setBandParams(5, { freq: 2400, gain: 3.4, q: 1.8 }), false, 'unchanged drag values must not trigger persistence or DSP updates');
assert.equal(dragEvents, 1, 'unchanged pointer updates must not emit redundant model changes');
assert.equal(dragEq.setBandParams(-1, { gain: 2 }), false, 'atomic drag must reject invalid band indices');
dragEq.setType(5, 'lowpass');
assert.equal(dragEq.setBandParams(5, { gain: 9, freq: 2600 }), true, 'cut-filter graph editing should update both cutoff frequency and passband gain');
assert.equal(dragEq.gains[5], 9, 'low/high-cut filters must accept editable passband gain');
