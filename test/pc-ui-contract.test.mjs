'use strict';
// Fast source-contract tests for desktop UI behavior; no browser/Electron required.
const fs = require('fs');
const assert = require('assert');
const read = (p) => fs.readFileSync(require('path').join(__dirname, '..', p), 'utf8');
const components = read('renderer/js/components.js');
const sheets = read('renderer/js/sheets.js');
const views = read('renderer/js/views.js');
const playerUi = read('renderer/js/player-ui.js');
const css = read('renderer/style.css');

assert(components.includes("if (opts.spectrum && cur)"), 'playlist spectrum must be attached only to the current track row');
assert(views.includes("{ spectrum: false }"), 'global search rows must not render playlist spectrum');
assert(sheets.includes("spectrumCanvas('eq-live-spectrum')") && sheets.includes('canvas, liveSpectrum'), 'equalizer must render the live FFT analyzer');
assert(playerUi.includes('function paintVolumeRange') && playerUi.includes('paintVolumeRange(vol, p.volume)'), 'mini and full player volume sliders must render a filled track');
assert(css.includes('.pl-head { justify-content: center;'), 'playlist header must be centered');
assert(css.includes('.dlpanel { width: min(640px, 100%); margin: 0 auto 18px;'), 'download panel must be centered');
assert(css.includes('backdrop-filter: blur(30px) saturate(1.35)'), 'download panel must use glass blur');
assert(css.includes('backdrop-filter: blur(18px) saturate(1.2)'), 'track rows must use glass blur');
assert(css.includes('backdrop-filter: blur(36px) saturate(1.4)'), 'modal sheets must use glass blur');

console.log('All PC UI contract checks passed.');
