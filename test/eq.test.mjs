import assert from 'node:assert/strict';
import { BARS, SpectrumModel } from '../renderer/js/eq.js';

const spectrum = new SpectrumModel();
assert.equal(BARS, 64, 'desktop spectrum should expose 64 logarithmic bands');
const analyser = {
  frequencyBinCount: 1024,
  level: -28,
  getFloatFrequencyData(target) { target.fill(this.level); },
};
spectrum.attach(analyser, 48000);
spectrum.update();
assert.ok(spectrum.bars.some((value) => value > 0.1), 'FFT input should produce visible spectrum bars');
assert.ok(spectrum.peaks.some((value) => value > 0.1), 'peak hold should capture transient bar levels');
const peak = Math.max(...spectrum.peaks);
analyser.level = -120;
spectrum.update();
assert.ok(Math.max(...spectrum.bars) < peak, 'bars should decay when the signal falls');
assert.ok(Math.max(...spectrum.peaks) >= peak - 0.01, 'peak markers should decay slower than live bars');
spectrum.reset();
assert.equal(Math.max(...spectrum.bars), 0, 'reset should clear live bars');
assert.equal(Math.max(...spectrum.peaks), 0, 'reset should clear peak hold');
console.log('Spectrum analyzer tests passed.');
