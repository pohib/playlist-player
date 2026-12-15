import fs from 'node:fs';
import { spawnSync } from 'node:child_process';
import path from 'node:path';
import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';

// Fast source-contract tests for desktop UI behavior; no browser/Electron required.
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const read = (p) => fs.readFileSync(path.join(root, p), 'utf8');
const components = read('renderer/js/components.js');
const sheets = read('renderer/js/sheets.js');
const views = read('renderer/js/views.js');
const playerUi = read('renderer/js/player-ui.js');
const equalizer = read('renderer/js/eq.js');
const css = read('renderer/style.css');
const app = read('renderer/js/app.js');
const prefs = read('renderer/js/prefs.js');
const main = read('main.js');

assert.ok(components.includes("if (opts.spectrum && cur)"), 'playlist spectrum must be attached only to the current track row');
assert.ok(sheets.includes('const saveQueue = async () =>') && sheets.includes('p.queue.slice(Math.max(0, p.position))') && sheets.includes('ctx.lib.transferTracks([tracks[i].id], owner.id, id, false)'), 'queue sheet must save the current and upcoming queue into a new playlist while preserving order and cloning offline assets');
assert.ok((playerUi.match(/max: 1000, step: 1/g) || []).length >= 2, 'mini and full player volume sliders must expose 1001 precise positions');
assert.ok(playerUi.includes('p.volume * 1000') && playerUi.includes('e.target.value / 1000'), 'Windows volume slider must map its 0–1000 range to normalized audio volume');
const playback = read('renderer/js/player.js');
assert.ok(playback.includes('this.audio.preservesPitch = true') && playback.includes('this.audio.webkitPreservesPitch = true'), 'desktop playback speed must preserve pitch across Chromium variants');
assert.match(playback, /Math\.min\(2, Math\.max\(0\.5, rate\)\)/, 'desktop playback speed must stay in the supported 0.5x–2x range');
assert.ok(views.includes("{ spectrum: false }"), 'global search rows must not render playlist spectrum');
assert.ok(sheets.includes('const postSpectrum = ctx.player.spectrum, preSpectrum = ctx.player.preEqSpectrum') && sheets.includes('canvas.eqcurve') && !sheets.includes('eq-live-spectrum'), 'live FFT analyzer must be integrated into the EQ response graph without a duplicate standalone panel');
assert.ok(sheets.includes("Настройки спектроанализатора") && sheets.includes("Чувствительность") && sheets.includes("Сглаживание") && sheets.includes("Спад пиков") && sheets.includes("Диапазон шкалы dBFS") && sheets.includes("makeSpectrumSetting('Диапазон шкалы dBFS', 'rangeDb', 24, 192, 24"), 'EQ spectrum analyzer must expose independent sensitivity, smoothing, peak decay and dBFS range controls');
assert.ok(sheets.includes("ctx.player.spectrum?.configure?.(settings)") && sheets.includes("ctx.player.preEqSpectrum?.configure?.(settings)"), 'pre- and post-EQ analyzers must receive the same live spectrum settings');
assert.ok(read('renderer/js/components.js').includes('const now = performance.now(); const sp = spectrumSrc.spectrum; sp.update(now); spectrumSrc.preEqSpectrum?.update(now);') && read('renderer/js/player.js').includes('this.preEqSpectrum.attach(preAn, ctx.sampleRate, preFastAn)') && read('renderer/js/player.js').includes('this.spectrum.attach(an, ctx.sampleRate, fastAn)'), 'pre- and post-EQ analyzers must share one animation timestamp for refresh-rate-independent response');
assert.ok(css.includes('.eq-pro-sheet .eq-spectrum-settings-grid') && css.includes('grid-template-columns:repeat(3,minmax(0,1fr))'), 'spectrum tuning controls must use a compact responsive layout');

assert.ok(!css.includes('.eq-live-spectrum'), 'obsolete standalone spectrum panel styling must be removed');
assert.ok(playerUi.includes('function paintVolumeRange') && playerUi.includes('paintVolumeRange(vol, p.volume)'), 'mini and full player volume sliders must render a filled track');
assert.ok(playerUi.includes('p.setShuffle(!p.shuffle)') && playerUi.includes('p.cycleRepeat()') && playerUi.includes("'aria-pressed': String(p.shuffle)"), 'mini-player shuffle and repeat controls must invoke actual playback state changes');
assert.ok(css.includes('.pl-head { justify-content: center;'), 'playlist header must be centered');
assert.ok(css.includes('.dlpanel { width: min(640px, 100%); margin: 0 auto 18px;'), 'download panel must be centered');
assert.ok(css.includes('backdrop-filter: blur(30px) saturate(1.35)'), 'download panel must use glass blur');
const cssRules = [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)];
assert.ok(css.includes('.trow { background: linear-gradient') && !cssRules.some(([, selector, body]) => selector.includes('.trow') && /backdrop-filter\s*:/.test(body)), 'track rows must retain their glass surface without per-row backdrop-filter compositing layers');
const miniBlurValues = cssRules.filter(([, selector]) => selector.includes('.mini')).flatMap(([, , body]) => [...body.matchAll(/(?:-webkit-)?backdrop-filter\s*:\s*blur\((\d+)px/g)].map(([, value]) => Number(value)));
assert.ok(miniBlurValues.length > 0 && miniBlurValues.every((value) => value <= 18), 'all mini-player surfaces and hover states must keep blur at or below 18px');
assert.ok(css.includes('backdrop-filter: blur(36px) saturate(1.4)'), 'modal sheets must use glass blur');

const informalAddress = /\b(ты|тебе|тебя|твой|твоя|твои|твоё|твоего|твоей|твоим|твою|можешь|нажми|выбери|введи|открой|перезапусти|укажи|подключи|перетащи|добавь|вставь|сохрани|проверь|запусти|перейди|скачай|установи|создай|авторизуйся|выйди|привяжи|попробуй|посмотри|включи|отключи)\b/i;
for (const file of ['README.md', 'build-windows.bat', 'renderer/js/views.js', 'renderer/js/sheets.js']) {
  assert.doesNotMatch(read(file), informalAddress, `informal second-person wording must not appear in ${file}`);
}
assert.ok(css.includes('/* ===== Визуальная полировка PC-интерфейса ===== */'));
assert.ok(read('renderer/index.html').includes('js/boot-guard.js'), 'startup guard must load before the application module');
assert.ok(read('renderer/index.html').includes('boot-loading'), 'HTML must show a visible startup state before app mount');
assert.match(read('renderer/js/app.js'), /mount\(\);\s*buildTop\(\);\s*render\(\);\s*window\.__app = ctx;/, 'the UI must mount before asynchronous initialization');
assert.match(read('renderer/js/app.js'), /const mediaTask = initMedia\(\)[\s\S]*const libraryTask = \(async \(\) => \{[\s\S]*await lib\.load\(\)[\s\S]*Promise\.allSettled\(\[mediaTask, libraryTask\]\)/, 'library loading must not wait for media server initialization');
assert.match(read('renderer/js/app.js'), /app\.replaceChildren\(topEl, contentEl\)/, 'mounting the application must replace the initial boot screen instead of leaving it visible');
assert.doesNotMatch(read('renderer/js/app.js'), /app\.append\(topEl, contentEl\)/, 'the initial boot screen must not remain beside the mounted application');
assert.ok(read('renderer/js/app.js').includes('window.__playlistBootFailed?.(error)'), 'fatal boot errors must be surfaced to the user');
assert.ok(read('renderer/js/boot-guard.js').includes("addEventListener('unhandledrejection'"), 'unhandled startup rejections must be reported');
assert.ok(read('renderer/style.css').includes('.boot-error[hidden]'), 'startup diagnostics must have a visible styled state');


assert.ok(playerUi.includes("title: 'Перемешать'") && playerUi.includes("title: p.repeatMode === 'one' ? 'Повтор трека'"), 'mini player must expose shuffle and repeat modes');
assert.ok(playerUi.includes('const prefsKey = () =>') && playerUi.includes('if (t.id !== lastTrackId || prefsKey() !== lastPrefs) { build(); return; }'), 'mini-player rebuilds must be limited to track and presentation changes');
assert.ok(equalizer.includes('bands: 8') && equalizer.includes('maxBands: 16') && equalizer.includes("'lowpass', 'highpass'"), 'desktop equalizer must provide eight default bands, sixteen available slots and multiple filter types');
assert.ok(sheets.includes("canvas.addEventListener('pointerdown'") && sheets.includes('eq.setBandParams(dragBand, values)'), 'equalizer response curve must be directly editable through the atomic band update path');
assert.ok(sheets.includes('individualDb.forEach((responseDb, band)') && sheets.includes('band === selectedBand') && sheets.includes('const bandCurvePaths = new Array(eq.gains.length)') && sheets.includes('traceSmoothCurve(strokePath, responseDb') && sheets.includes('c.stroke(cachedPath.stroke)') && sheets.includes('globalAlpha = band === selectedBand ? (active ? 1 : .38) : (active ? .52 : .16)'), 'EQ graph must render cached individual filter responses and visually focus the selected band');
assert.ok(sheets.includes('unwrapPhaseRadians(totalPhase)') && sheets.includes('eq-graph-toolbar') && sheets.includes('eq-phase-toggle') && sheets.includes('aria-pressed') && sheets.includes("phaseToggle.textContent = showPhase ? 'Фаза: вкл' : 'Фаза: выкл'"), 'EQ graph must expose an accessible phase-response overlay with phase unwrapping');
assert.ok(sheets.includes("solo ? (stage === 0 ? 'bandpass' : 'peaking')") && sheets.includes('eq.soloBand == null || solo'), 'phase and magnitude plots must follow the actual solo band-pass chain');
assert.ok(sheets.includes('active = eq.enabled && !eq.bypassed[band] && (eq.soloBand == null || eq.soloBand === band)') && sheets.includes('analyzeBandInteraction(individual, activeBands, selectedBand)'), 'summed EQ response and interaction analysis must exclude disabled, bypassed and non-solo bands');
assert.ok(sheets.includes('individualDb:interaction.bandDb') && sheets.includes('totalDb:interaction.totalDb') && !sheets.includes('const individualDb = individual.map') && !sheets.includes('const totalDb = new Float32Array(graphPoints)'), 'EQ graph must reuse the interaction analysis dB buffers instead of recalculating the same logarithms');
assert.ok(equalizer.includes('export function unwrapPhaseRadians(values)'), 'phase unwrap helper must be available for deterministic unit tests');
assert.ok(sheets.includes("canvas.addEventListener('wheel'") && sheets.includes('event.shiftKey'), 'EQ graph must support fine Q adjustment with Shift + mouse wheel');
assert.ok(sheets.includes("!['bandpass','allpass'].includes(eq.types[dragBand])) values.gain") && sheets.includes('eq.setBandParams(dragBand, values)'), 'graph pointer-down and drag updates must use one atomic operation while allowing passband gain on low/high-cut filters');
assert.ok(css.includes('grid-template-columns:minmax(0,1.12fr) minmax(420px,.88fr)'), 'full player must use a wide desktop two-column layout');
assert.ok(css.includes('.eq-pro-sheet .bands { grid-template-columns:repeat(4,minmax(230px,1fr))'), 'desktop EQ bands must use readable four-column cards');
assert.ok(css.includes('.pl-head { width:100%; max-width:none; display:grid;'), 'playlist header must expand to desktop window width');
assert.ok(css.includes('.dlpanel { width:100%; max-width:none;'), 'download panel must expand to desktop window width');
assert.ok(css.includes('.metrics { width:100%; max-width:none;'), 'listening metrics must span the desktop content width');
assert.ok(css.includes('.recent { display:grid; width:100%;'), 'recently played must use the available desktop width');
assert.ok(views.includes("h('div.recent-meta', h('div.t', t.title), h('div.a', t.artist))") && css.includes('.rtile .recent-meta'), 'recently played cards must stack artist directly below the track title');
assert.ok(sheets.includes('input.band-number.band-freq') && sheets.includes('input.band-number.band-gain') && sheets.includes('input.band-number.band-q'), 'EQ bands must expose precise numeric frequency, gain and Q controls');
assert.ok(sheets.includes('freqNumber.min = minF.toFixed(1)') && sheets.includes('qNumber.closest(\'.band-q-value\').hidden = !showQ'), 'numeric EQ controls must follow frequency bounds and filter-specific Q visibility');
assert.ok(equalizer.includes('export const BARS = 96') && equalizer.includes('this.peaks = new Float32Array(BARS)'), 'spectrum analyzer must use 96 FFT bands with peak hold');
assert.ok(equalizer.includes('this.minFrequency = 20; this.maxFrequency = 20000') && equalizer.includes('this.minDb = -192; this.maxDb = 0'), 'spectrum analyzer must span 20 Hz–20 kHz and the expanded -192..0 dBFS range');
assert.ok(read('renderer/js/player.js').includes('an.fftSize = 8192') && read('renderer/js/player.js').includes('an.maxDecibels = 0'), 'audio analyzer must use a high-resolution FFT without a -10 dB ceiling');
assert.ok(sheets.includes('spectrumDbfsToY(spectrumLevelToDbfs(v, spectrumSensitivityDb), spectrumRangeDb, H)') && sheets.includes('const dbfs = -spectrumRangeDb * fraction') && sheets.includes('let spectrumRangeDb = clamp(Number(spectrumSettings.rangeDb) || 96, 24, 192)'), 'EQ spectrum must use its own persisted dBFS viewport and labels independently of the EQ response scale');
assert.ok(sheets.includes("eq.captureAB('A')") && sheets.includes("eq.selectAB('B')"), 'EQ UI must provide A/B snapshots and comparison');
assert.ok(sheets.includes('const graphPoints = 1024') && sheets.includes('new Float32Array(graphPoints)') && sheets.includes('20000])'), 'EQ response analyzer must render a high-resolution logarithmic frequency grid');
assert.ok(sheets.includes('lastDrawSignature') && sheets.includes('if (drawSignature === lastDrawSignature) return;'), 'unchanged EQ response graph must not be repainted on every analyzer frame');
assert.ok(sheets.includes('drawSpectrumOverlay') && sheets.includes('eq-spectrum-overlay') && sheets.includes('graphCanvasStack'), 'live spectrum must render on an independent overlay without repainting static EQ curves');
assert.ok(sheets.includes('eq-hover-overlay') && sheets.includes('drawHoverOverlay') && !sheets.includes('JSON.stringify([cacheKey, graphRangeDb, showPhase, hoverIndex'), 'EQ hover cursor must use its own canvas layer and must not invalidate the static response graph');
assert.ok(sheets.includes('requestAnimationFrame(drawHoverOverlay)') && sheets.includes('graphSnapshot.interaction.totalDb[index]'), 'EQ hover feedback must redraw independently while retaining the exact cached response readout');
assert.ok(sheets.includes('window.__eqPerf = eqPerfApi') && sheets.includes('snapshot()') && sheets.includes("measureEqStage('graph', drawCurve)") && sheets.includes("measureEqStage('spectrum', drawSpectrumOverlay)"), 'EQ must expose bounded opt-in DevTools profiling for frame cadence and each render stage');
assert.ok(sheets.includes('p95Ms') && sheets.includes('avgMs') && sheets.includes('cancelAnimationFrame(analyzerFrame)'), 'EQ profiling must report bounded average/p95/max timings and clean up its debug hook on close');
const staticEqGraphPainter = sheets.slice(sheets.indexOf('const drawCurve = () =>'), sheets.indexOf('const spectrumContext = spectrumOverlay.getContext'));
assert.ok(staticEqGraphPainter.length > 0 && !staticEqGraphPainter.includes('ctx.player.spectrum') && !staticEqGraphPainter.includes('preEqSpectrum'), 'static EQ graph painter must not sample or draw live spectrum data');
assert.ok(read('renderer/style.css').includes('.eq-curve-stack .eq-spectrum-overlay') && read('renderer/style.css').includes('pointer-events:none'), 'spectrum overlay must not intercept EQ graph editing gestures');
assert.ok(read('renderer/style.css').includes('.eq-pro-sheet .band { -webkit-backdrop-filter:none; backdrop-filter:none; }'), 'EQ band cards must avoid multiple expensive GPU backdrop-filter surfaces');
assert.ok(sheets.includes('const postSpectrum = ctx.player.spectrum, preSpectrum = ctx.player.preEqSpectrum') && sheets.includes('requestAnimationFrame(animateAnalyzer)'), 'EQ graph must overlay the live spectrum at animation-frame cadence');
assert.ok(sheets.includes('cancelAnimationFrame(analyzerFrame)'), 'EQ analyzer animation must stop when its window closes');
assert.ok(/if \(timestamp - lastMeterUpdate >= 33\)[\s\S]*?measureEqStage\('meters', updateLevelMeters\)[\s\S]*?measureEqStage\('spectrum', drawSpectrumOverlay\)/.test(sheets) && /new ResizeObserver\(\(\) => \{ refreshHoverOverlaySize\(\); requestAnimationFrame\(drawGraph\); \}\)/.test(sheets), 'EQ meters must keep a bounded update cadence while spectrum follows display frames and static graph redraws are resize/event-driven');
assert.ok(sheets.includes('if (!hoverOverlayDirty) return;') && sheets.includes('hoverOverlayDirty = true;') && sheets.includes('const hoverAccent = getComputedStyle(document.documentElement)'), 'unchanged hover layer must skip canvas work and reuse the cached theme accent');
assert.ok(sheets.includes("const drawGraph = () => measureEqStage('graph', drawCurve)") && !sheets.includes("measureEqStage('graph', drawCurve);\n      measureEqStage('spectrum'"), 'static EQ/phase graph must not be redrawn by the live analyzer loop');
assert.ok(sheets.includes('const meterUiCache = new WeakMap()') && sheets.includes('if (meta.textContent !== metaText) meta.textContent = metaText'), 'meter DOM updates must avoid unchanged text, width and status-class writes');
assert.ok(equalizer.includes('Array.isArray(analyserOrChannels)') && equalizer.includes('channelPeaks'), 'EQ level meters must aggregate stereo channels independently');
assert.ok(equalizer.includes('setBypass(i, value)') && equalizer.includes('setSolo(i)'), 'each EQ band must support independent bypass and solo');
assert.ok(equalizer.includes('this.stages[i].dry.gain') && equalizer.includes('this.stages[i].wet.gain'), 'EQ bands must use real dry/wet signal routing for bypass and solo');
assert.ok(sheets.includes('band-bypass') && sheets.includes('band-solo'), 'EQ interface must expose bypass and solo controls for each band');
assert.ok(css.includes('width:min(1280px,calc(100% - 48px))') && css.includes('left:50%; top:50%; transform:translate(-50%,-50%)'), 'wide desktop mini player must center transport controls independently of track metadata');
assert.ok(playerUi.includes('const patch = () =>') && playerUi.includes("const onPlayerState = () => { patch(); ensureSeekAnimation(); }") && playerUi.includes("p.on('state', onPlayerState)"), 'mini-player must patch playback state in place and keep its seek animation synchronized');
assert.ok(playerUi.includes('e.composedPath?.()') && playerUi.includes('controlClick'), 'mini-player control clicks must not bubble into the full-player opener after a state patch detaches the original event target');
assert.ok(playerUi.includes("if (wasMounted) miniRoot.style.animation = 'none';"), 'switching tracks must not replay the mini-player entrance animation');
assert.ok(css.includes('.scrim, .scrim .sheet, .scrim .sheet * { -webkit-app-region:no-drag; }'), 'sheet controls must remain clickable in frameless desktop windows');
assert.ok(playerUi.includes("h('div.transport-center'") && playerUi.includes("h('div.mini-tools'"), 'mini-player transport controls must have their own centered group');
assert.ok(playerUi.includes("const tools = h('div.mini-tools', favBtn") && playerUi.includes("h('div.line', cover, info, transport, ...(miniSpectrum ? [miniSpectrum] : []), tools)"), 'mini analyzer must occupy its own lane between centered transport and right-side controls');
assert.ok(playerUi.includes("document.body.classList.add('full-player-open')") && playerUi.includes("document.body.classList.remove('full-player-open')") && css.includes('body.full-player-open .mini'), 'mini-player must hide while the full player is open and return when it closes');
assert.ok(css.includes('grid-template-columns:58px minmax(150px,1fr) auto minmax(100px,.62fr) auto') && css.includes('.mini .mini-spectrum { grid-column:4;') && css.includes('.mini .mini-tools { grid-column:5;'), 'mini spectrum must have a dedicated grid lane between transport and right-side controls');
assert.ok(css.includes('width:min(1720px,calc(100% - clamp(24px,4vw,72px)))') && css.includes('backdrop-filter:blur(14px) saturate(1.2) !important'), 'mini-player must scale with the window and retain its glass surface with a compositor-friendly blur');
assert.ok(css.includes('transition-property:background-color,box-shadow,border-color,color,opacity,transform') && !css.includes('transition-property:background-color,background,box-shadow,border-color,color,opacity,transform,filter,backdrop-filter'), 'UI motion must avoid expensive animated gradients and CSS filters');
assert.ok(css.includes('@keyframes sheen { to { transform:translateX(139%); } }') && !css.includes('@keyframes sheen { to { left: 100%; } }'), 'cover sheen must animate compositor transforms rather than layout-affecting left offsets');
assert.ok(css.includes('@keyframes eqb { 0%,100% { transform:scaleY(.23); } 50% { transform:scaleY(1); } }'), 'track equalizer bars must animate transforms instead of per-frame layout height changes');
assert.ok(!css.includes('@keyframes gshift') && css.includes('.gtext { background: linear-gradient(100deg,'), 'decorative gradient text must not continuously repaint its background');
assert.ok(css.includes('transition-property:background-color,border-color,color,opacity,transform !important'), 'interactive UI transitions must avoid repaint-heavy box-shadow interpolation');
assert.ok(css.includes('@media (prefers-reduced-motion:reduce)') && css.includes('transition-duration:.16s !important') && !css.includes('transition-duration: .01ms !important'), 'reduced-motion preference must not collapse all interface transitions to effectively zero duration');
assert.ok(css.includes('1.6.26: compositor-friendly motion') && css.includes('.mini:hover') && css.includes('transition-property:box-shadow,border-color,opacity,transform !important'), 'mini-player hover must not animate its glass background or backdrop filter');
assert.ok(!css.includes('margin-left:clamp(280px,28vw,350px)') && css.includes('@media (max-width:720px) { .mini .mini-tools .mini-spectrum { display:none; }'), 'mini spectrum must not use viewport-based margins that can push it under transport controls and must yield on narrow windows');
assert.ok(css.includes('.full .volrow {') && css.includes('border-radius:18px') && css.includes('border:1px solid rgba(255,255,255,.15)'), 'full-player volume control must be a rounded glass panel');
assert.ok(equalizer.includes('sensitivityDb') && equalizer.includes('peakFall') && equalizer.includes('configure(values'), 'spectrum analyzer must expose persistent sensitivity and peak controls');
assert.ok(equalizer.includes('this.truePeakIntervalMs = 100') && equalizer.includes('lastTruePeakUpdate') && equalizer.includes('const measureTruePeak ='), 'expensive windowed-sinc true-peak reconstruction must be rate-limited while sample peak and RMS remain live');
assert.ok(equalizer.includes('const TRUE_PEAK_KERNELS = new Map()') && equalizer.includes('function truePeakKernel(factor, taps)'), 'true-peak sinc and window coefficients must be precomputed and reused instead of evaluating trigonometric functions for every audio sample');
assert.ok(sheets.includes("eq.captureAB('A')") && sheets.includes("eq.selectAB('B')"), 'equalizer UI must support A/B snapshots and switching');
assert.ok(css.includes('grid-template-columns:repeat(4,minmax(230px,1fr))') && css.includes('width:min(1680px,calc(100vw - 48px))'), 'EQ workbench must expand and use readable four-column band cards');

assert.ok(compactSpectrumContract(), 'mini spectrum must draw gradient bars before white peak markers and use theme accent colors');
function compactSpectrumContract() {
  const renderer = read('renderer/js/components.js');
  return renderer.includes("getPropertyValue('--a-rgb')") &&
    renderer.includes("const phase = (performance.now() * 0.000035) % 1") &&
    renderer.includes("g.addColorStop(.28, 'rgba(' + a + ',.98)')") &&
    renderer.includes("g.addColorStop(.52, 'rgba(' + b + ',.96)')") &&
    renderer.includes("g.addColorStop(.76, 'rgba(' + a + ',.92)')") &&
    !renderer.includes('const brightA = tint(a, .62), brightB = tint(b, .72)') &&
    renderer.includes("ctx.shadowColor = 'rgba(0,0,0,.62)'") &&
    renderer.indexOf('ctx.fillStyle = g;') < renderer.indexOf("ctx.fillStyle = 'rgba(255,255,255,.98)'");
}
assert.ok(css.includes('height:clamp(210px,30vh,340px)') && css.includes('opacity:.88'), 'full-player spectrum must have a larger readable canvas');
assert.ok(css.includes('grid-template-columns:repeat(4,minmax(0,1fr))') && css.includes('overflow-x:hidden'), 'EQ bands must fit four compact cards without horizontal scrolling');
assert.ok(css.includes('--glass-outline:rgba(255,255,255,.085)') && css.includes('inset 0 1px 0 var(--glass-inner)'), 'app surfaces must use unified soft glass outlines and shadows');

// Keep the spectrum geometry, gradient rendering, and EQ keyboard interaction contracts in the release gate.
assert.ok(/src\.connect\(preAn\);[\s\S]*?preAn\.connect\(inp\);[\s\S]*?out\.connect\(an\);[\s\S]*?an\.connect\(ctx\.destination\)/.test(read('renderer/js/player.js')) && read('renderer/js/player.js').includes('this.preEqSpectrum.attach(preAn, ctx.sampleRate, preFastAn)') && read('renderer/js/player.js').includes('this.spectrum.attach(an, ctx.sampleRate, fastAn)'), 'audio graph must measure source before EQ and processed output separately while allowing an independent transient analyzer branch');
assert.ok(read('renderer/js/components.js').includes('const now = performance.now(); const sp = spectrumSrc.spectrum; sp.update(now); spectrumSrc.preEqSpectrum?.update(now);'), 'pre-EQ spectrum must update with the shared animation timestamp as the post-EQ analyzer');
assert.ok(sheets.includes('spectrumModeToggle') && sheets.includes("spectrumMode = ({ post:'pre', pre:'compare', compare:'post' })[spectrumMode]") && sheets.includes('trace(preBars') && sheets.includes('trace(postBars'), 'EQ graph must switch between pre-EQ, post-EQ and comparison spectrum views');
assert.ok(read('renderer/js/ui-core.js').includes('syncSheetVisibility') && read('renderer/js/ui-core.js').includes("classList.toggle('modal-sheet-open', stack.length > 0)"), 'opening any sheet must track modal visibility across nested sheets');
assert.ok(css.includes('body.modal-sheet-open .mini') && css.includes('body.context-menu-open .mini') && css.includes('visibility:hidden') && css.includes('z-index:1200 !important'), 'modal sheets and track/playlist action menus must fully cover the mini-player');
assert.ok(read('renderer/js/ui-core.js').includes("classList.add('context-menu-open')") && read('renderer/js/ui-core.js').includes("classList.remove('context-menu-open')"), 'opening and closing track/playlist action menus must manage their overlay state');
assert.ok(css.includes('z-index: 1300;') && css.includes('z-index: 1301;'), 'track and playlist action menus must stack above the mini-player');
assert.ok(css.includes('max-height:calc(100dvh - 24px)') && css.includes('overflow-y:auto !important') && css.includes('.scrim > .sheet .sb'), 'modal sheets must remain inside the viewport and scroll internally on short windows');
console.log('All PC UI contract checks passed.');

// Parse every shipped JavaScript module before packaging. The previous renderer startup
// regression escaped the unit tests because ES modules were not imported by Node tests.
function collectJavaScript(dir) {
  return fs.readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) return collectJavaScript(full);
    return entry.isFile() && /\.(?:c?js|mjs)$/.test(entry.name) ? [full] : [];
  });
}
const jsFiles = [
  ...collectJavaScript(path.join(root, 'renderer')),
  ...collectJavaScript(path.join(root, 'main')),
  path.join(root, 'main.js'),
  path.join(root, 'preload.js'),
];
assert.ok(jsFiles.some((file) => path.resolve(file) === path.resolve(root, 'renderer', 'js', 'player-ui.js')), 'player-ui.js must be included in the shipped JavaScript syntax scan');
const playerUiSyntax = spawnSync(process.execPath, ['--check', path.join(root, 'renderer/js/player-ui.js')], { encoding: 'utf8' });
assert.equal(playerUiSyntax.status, 0, `player-ui.js must parse before packaging:\n${playerUiSyntax.stderr || playerUiSyntax.stdout}`);
for (const file of jsFiles) {
  const checked = spawnSync(process.execPath, ['--check', file], { encoding: 'utf8' });
  assert.equal(checked.status, 0, `JavaScript syntax error in ${path.relative(root, file)}:\n${checked.stderr || checked.stdout}`);
}

// Verify every relative static import in the renderer exists in the packaged tree.
for (const file of collectJavaScript(path.join(root, 'renderer/js'))) {
  const source = fs.readFileSync(file, 'utf8');
  for (const match of source.matchAll(/(?:from\s*|import\s*)['"]([^'"]+)['"]/g)) {
    if (!match[1].startsWith('.')) continue;
    const target = path.resolve(path.dirname(file), match[1]);
    assert.ok(fs.existsSync(target), `Missing renderer import ${match[1]} in ${path.relative(root, file)}`);
  }
}
assert.doesNotMatch(sheets, /keepScreenAwake|Не давать экрану гаснуть|setKeepAwake/, 'screen-awake setting must not be exposed in PC settings');
assert.doesNotMatch(read('renderer/js/prefs.js'), /keepScreenAwake/, 'screen-awake preference must be removed from PC settings');
assert.doesNotMatch(read('renderer/js/app.js'), /keepScreenAwake|setKeepAwake/, 'PC startup must not toggle display sleep');


assert.ok(read('renderer/js/store.js').includes('async setTrackCover('), 'tracks must support persistent custom artwork');
assert.ok(read('renderer/js/store.js').includes('async resetTrackCover('), 'tracks must support restoring original artwork');
assert.ok(read('renderer/js/media.js').includes('t.customCoverPath ? fileUrl(t.customCoverPath)'), 'custom artwork must be used before source artwork');
assert.ok(read('renderer/js/sheets.js').includes('Изменить обложку'), 'track editor must expose artwork editing');
assert.doesNotMatch(read('main.js'), /powerSaveBlocker|power:keepAwake|blockerId/, 'display sleep prevention must be removed from main process');
assert.doesNotMatch(read('preload.js'), /setKeepAwake|power:keepAwake/, 'display sleep prevention must be removed from preload bridge');

const mainSource = read('main.js');
assert.ok(mainSource.indexOf('createWindow();') < mainSource.indexOf('mediaReady = media.start();'), 'BrowserWindow must open before the local media server starts');
assert.match(mainSource, /handle\('fs:url', async \(p\) => \{ await mediaReady;/, 'media URLs must wait until the local server is ready');

assert.ok(read('renderer/js/player-ui.js').includes("stageHost.addEventListener('pointerup'"), 'full player must support swipe navigation on the cover');
assert.ok(read('renderer/style.css').includes('@keyframes pc-cover-out-left'), 'cover swipe transitions must be animated');

assert.match(read('main.js'), /key === 'f12' \|\| \(key === 'i' && input\.control && input\.shift\)/, 'installed Windows build must expose DevTools via F12 and Ctrl+Shift+I');
assert.ok(read('main.js').includes("on('console-message'"), 'renderer console errors must be logged with source locations');
assert.ok(read('main.js').includes("on('render-process-gone'"), 'renderer crashes must be logged');
assert.ok(read('renderer/js/boot-guard.js').includes('event.filename'), 'startup diagnostics must include source filename');
assert.ok(read('renderer/js/boot-guard.js').includes('event.lineno'), 'startup diagnostics must include source line');

assert.doesNotMatch(read('main.js'), /loadFile\([\s\S]*?openDevTools\(/, 'DevTools must not open automatically on application startup');
assert.ok(playerUi.includes("h('div.ta', t.artist || 'Неизвестный исполнитель')"), 'mini-player must always show the track artist');
assert.ok(read('main.js').includes("failed to load index.html"), 'main process must log HTML load failures');

assert.ok(components.includes('const count = Math.max(1, Math.min(BARS, Math.floor(w / Math.max(2, 2 * dpr))))'), 'spectrum renderer must reduce bar count for narrow canvases');
assert.ok(components.includes('spectrumDbfsToMeterHeight(spectrumLevelToDbfs(level, sensitivityDb), displayRangeDb)') && components.includes('surface:target') && components.includes('prefs.get(SPECTRUM_RANGE_PREFS[target])') && components.includes('canvas.surface === surface') && components.includes('const displayRangeDb = c.rangeDb ?? 96'), 'each external spectrum surface must use its own persisted dBFS range and update live without affecting the other surfaces');
assert.ok(components.includes("mini:'app.spectrum.range.mini'") && components.includes("full:'app.spectrum.range.full'") && components.includes("playlist:'app.spectrum.range.playlist'") && playerUi.includes("spectrumCanvas('', 'mini')") && playerUi.includes("spectrumCanvas('', 'full')") && components.includes("spectrumCanvas('spec', 'playlist')"), 'mini, full and playlist spectra must be explicitly classified as separate surfaces');
assert.ok(sheets.includes("h('div.gh', 'ДИАПАЗОН ШКАЛЫ DBFS')") && sheets.includes('Диапазон шкалы dBFS для каждого спектра настраивается независимо.') && sheets.includes("['app.spectrum.range.playlist', 'Список треков']") && sheets.includes("['app.spectrum.range.mini', 'Мини-плеер']") && sheets.includes("['app.spectrum.range.full', 'Полный плеер']") && sheets.includes('Диапазон шкалы dBFS · ${label}') && sheets.includes('step:24'), 'all three independent dBFS ranges and their explanation must live in one settings group');
assert.ok(sheets.includes("step: '0.1'") && equalizer.includes('Math.round(v * 10) / 10') && sheets.includes('requestAnimationFrame(flush)'), 'EQ band gain must support 0.1 dB precision while coalescing vertical-slider updates to display frames');
assert.ok(components.includes('Math.max(0, Math.min(bw / 2, 3 * dpr))'), 'roundRect radius must never become negative');
assert.ok(playerUi.includes("h('div.mini-tools', favBtn") && playerUi.includes("...(miniSpectrum ? [miniSpectrum] : []), tools"), 'mini spectrum must be a separate grid item, not nested inside the right-side tools group');
assert.ok(equalizer.includes('butterworthQ') && equalizer.includes('this.filterChains') && equalizer.includes('setSlope(i, value)'), 'EQ must implement true cascaded low/high-pass slopes');
assert.ok(sheets.includes('filter-slope') && sheets.includes('eq.slopes[i] / 12'), 'EQ sheet must expose the active low/high-pass slope');
assert.ok(css.includes('grid-template-columns:58px minmax(0, 1fr) minmax(0, 1.35fr)') && css.includes('.mini .transport-center { position:absolute; left:50%;'), 'mini transport must stay centered independently of metadata and right-side tools');

assert.ok(sheets.includes("const resetButton = h('button.btn.sm.danger.eq-reset'") && sheets.includes("onclick: () => { eq.reset(); selectedBand = 0; updateSliders();"), 'EQ reset must be an in-body action that updates the visible controls');
assert.ok(css.includes('width:min(1840px,calc(100vw - 28px))') && css.includes('grid-template-columns:repeat(4,minmax(0,1fr))'), 'EQ workbench must use available desktop width without card minimum-width overflow');
assert.ok(css.includes('.eq-pro-sheet .eq-ab-buttons { display:flex; flex-wrap:wrap; align-items:center; justify-content:flex-start; gap:10px; padding:6px 4px 4px; margin:0; }'), 'A/B controls must have consistent internal spacing and bottom padding');

assert.ok(css.includes('grid-template-columns:58px minmax(150px,1fr) 176px minmax(110px,.9fr) auto') && css.includes('.mini .mini-spectrum {') && css.includes('grid-column:4'), 'mini analyzer must have a dedicated grid lane between the center transport and right-side controls');
assert.ok(css.includes('.full .fbg { z-index:0; pointer-events:none; }') && css.includes('.full .fbg canvas.spec { z-index:0 !important; opacity:.34 !important;') && css.includes('.full .fbody { position:relative; z-index:2; }'), 'full player spectrum must remain a translucent background behind every interactive player element');
assert.ok(css.includes('border-color:rgba(255,255,255,.055) !important') && css.includes('.pcard:hover, .trow:hover'), 'hover treatment must avoid hard accent outlines and use soft glass lighting');
assert.ok(sheets.includes("canvas.dataset.dragMode = event.altKey ? 'q' : 'curve'") && sheets.includes('Math.exp(delta * 0.012)'), 'EQ graph must support continuous Q adjustment by Alt-dragging the selected handle');
assert.ok(sheets.includes('qHandleXs') && sheets.includes("canvas.dataset.dragMode = 'q-width'") && sheets.includes('octavesToQ(halfOctaves * 2)'), 'selected Bell/Notch bands must expose draggable bandwidth handles for Q adjustment');
assert.ok(sheets.includes("canvas.addEventListener('keydown'") && sheets.includes("event.key === 'ArrowLeft'") && sheets.includes("event.key === 'Home'"), 'EQ graph must support keyboard frequency, gain, Q, and per-band reset controls');
assert.ok(sheets.includes("event.key === '[' || event.key === ']'") && sheets.includes("event.key.toLowerCase() === 'b'") && sheets.includes("event.key.toLowerCase() === 's'"), 'EQ graph must support keyboard band selection, bypass and solo');
assert.ok(sheets.includes("event.key.toLowerCase() === 'c'") && sheets.includes("event.key.toLowerCase() === 'v'") && sheets.includes('eq.copyBand(i)') && sheets.includes('eq.pasteBand(i, copiedBand)'), 'EQ should copy and paste a complete selected band with Ctrl+C/Ctrl+V');
assert.ok(sheets.includes("h('button.band-head'") && sheets.includes('Выбрать полосу B'), 'EQ band cards should allow direct selection from their headers');
assert.ok(components.includes('Math.max(4 * dpr, heightFor(bars[source]) * hh)') && components.includes('if (peakLevel > 0.015)'), 'spectrum bars must map calibrated dBFS levels to visible height and keep peak caps separate');
assert.ok(components.includes('ctx.roundRect(x, hh - bh, bw, bh, Math.min(radius,'), 'rounded spectrum columns must use their actual FFT height rather than the corner radius as the rectangle height');
assert.ok(css.includes('.mini .mini-tools {') && css.includes('overflow:visible;') && css.includes('.mini .mini-tools .ibtn { flex:0 0 34px;') && css.includes('grid-column:5'), 'mini analyzer must not cover or hide the right-side controls');
const playlistActionMenus = views.slice(views.indexOf('export function playlistMenu'), views.indexOf('function emptyState')) + views.slice(views.indexOf('export function trackMenu'), views.indexOf('// ======================= плейлист')) + views.slice(views.indexOf('export function playlistToolsMenu'), views.indexOf('/** Плавающая панель'));
assert.ok(playlistActionMenus.includes("label: 'Добавить аудиофайлы'") && playlistActionMenus.includes("label: 'Изменить название'") && !/label:\s*[^,\n]*…/.test(playlistActionMenus), 'playlist and track ellipsis menus must use clean action labels without trailing ellipses');

assert.ok(css.includes('.mini .mini-tools .ibtn.on') && css.includes('.mini .mini-tools .ibtn.off') && css.includes('.mini .mini-tools .ibtn.on:hover') && css.includes('.mini .mini-tools .ibtn.off:hover') && !/\.mini:hover\s*\{[^}]*filter:\s*brightness/i.test(css), 'mini-player states must be distinct and hover must not brighten the glass surface');
assert.ok(css.includes(':focus-visible,') && css.includes('outline:none !important') && css.includes('0 0 12px 3px rgba(var(--a-rgb),.22)') && css.includes('backdrop-filter:blur(14px) saturate(1.45)'), 'keyboard focus must use a soft blurred theme bloom instead of a sharp outline');
assert.ok(css.includes('.mini {') && css.includes('backdrop-filter:blur(14px) saturate(1.2)') && css.includes('.mini::before') && css.includes('.mini:focus-within'), 'mini-player must use layered frosted glass with a compositor-friendly blur and subtle theme glow');

assert.ok(sheets.includes("const eqStatus = h('div.grow', eq.enabled ? 'Эквалайзер включён' : 'Эквалайзер выключен')") && sheets.includes("eqStatus.textContent = eq.enabled ? 'Эквалайзер включён' : 'Эквалайзер выключен'"), 'EQ toolbar status must reflect the master enabled state initially and after every model change');

assert.ok(equalizer.includes('resetBand(i)') && sheets.includes("classList") && sheets.includes("band-reset") && sheets.includes('eq.resetBand(i)'), 'each EQ band must expose an independent reset control');

assert.ok(/phase:\s*unwrapPhaseRadians\(totalPhase\)/.test(sheets) && sheets.includes('graphSnapshot.phase[index]') && sheets.includes('фаза: ${') && sheets.includes('hoverReadoutPhase !== showPhase'), 'EQ graph must retain the unwrapped phase response and expose the phase at the hovered frequency');
assert.ok(sheets.includes('graphRangeDb, showPhase, width, height') && sheets.includes('responsePaths.totalPath') && sheets.includes('responsePaths.withoutPath') && sheets.includes('traceSmoothCurve(totalPath, totalDb, (db) => projectResponseY(db, H), W)'), 'changing the dB range must reproject cached summed and counterfactual EQ responses without recalculating DSP');
assert.ok(sheets.includes('band-param-controls') && sheets.includes("h('span.lbl2', 'ЧАСТОТА')") && sheets.includes("h('span.lbl2.q-label', { hidden: !showQ }, 'Q')"), 'frequency and Q labels must be directly above their corresponding sliders');
assert.ok(sheets.includes("b.querySelector('.band-q input[type=range]')"), 'Q visibility updates must target the Q slider wrapper, not the frequency slider');
assert.ok(sheets.includes('clientX:event.clientX, clientY:event.clientY') && sheets.includes('const pt = graphValues(pointer)') && sheets.includes('const graphContentRect = ()') && sheets.includes('(event.clientX - rect.left) / rect.width') && sheets.includes('(event.clientY - rect.top) / rect.height') && !sheets.includes('event.offsetX'), 'EQ hover and drag coordinates must use the live fractional canvas content box shared with graph hit testing');
assert.ok(sheets.includes("const issuePanel = h('div.eq-issues'") && css.includes('.eq-pro-sheet .eq-issues { height:196px; min-height:196px;'), 'EQ response analysis must reserve stable layout space so detected peaks cannot move band cards');
assert.ok(sheets.includes('graphReadout.textContent') && sheets.includes('итог:'), 'EQ graph hover readout must expose selected-band contribution and total response');
assert.ok(sheets.includes('event.shiftKey) { selectedBand = hit.i; eq.setBypass(hit.i, !eq.bypassed[hit.i])'), 'Shift-clicking a band marker must toggle its bypass without dragging the curve');
assert.ok(sheets.includes('eq-band-legend') && sheets.includes('Выбрать полосу B'), 'EQ graph must expose direct band selection controls');
assert.ok(sheets.includes('eq.addBand(frequency, gain)') && sheets.includes('eq.addBand()') && sheets.includes('eq.removeBand(selectedBand)') && sheets.includes("canvas.addEventListener('dblclick'"), 'EQ UI must create graph points by double-click or button and remove the selected point');
assert.ok(sheets.includes('Array.from({ length: eq.gains.length }') && sheets.includes('filters.slice(0, eq.gains.length)'), 'EQ graph and band cards must follow the dynamic point count');
assert.ok(css.includes('.eq-band-legend') && css.includes('.eq-readout'), 'EQ contribution legend and readout must be styled');

assert.ok(equalizer.includes('analyzeBandInteraction') && equalizer.includes('withoutSelectedDb') && equalizer.includes('cancellationDb'), 'EQ DSP analysis must calculate the counterfactual response and opposing-band compensation');
assert.ok(equalizer.includes('findResponseIssues') && sheets.includes('Выраженный пик') && sheets.includes('Применить к B'), 'EQ should detect prominent response peaks/dips and offer explicit, non-automatic corrections');
assert.ok(css.includes('.eq-issues') && css.includes('.eq-issue'), 'EQ response recommendations must have a dedicated responsive panel');
assert.ok(sheets.includes('calculateHeadroom(interaction.totalDb, eq.outputGain)') && sheets.includes('headroomApply') && sheets.includes('целевой −1 dBFS'), 'EQ UI must report measured response headroom and offer an explicit output-gain correction');
assert.ok(equalizer.includes('calculateEqResponseDb') && equalizer.includes('this.headroom = calculateHeadroom(response.responseDb, this.outputGain)') && equalizer.includes('Math.pow(10, this.outputGain / 20)'), 'EQ model must calculate headroom diagnostics without applying automatic attenuation to the signal');
assert.ok(equalizer.includes('const autoGainDb = 0') && equalizer.includes('const outputPeakDb = peakResponseDb + Number(outputGainDb || 0)'), 'headroom must reflect the actual non-auto-compensated output level');
assert.ok(sheets.includes('Output Gain ${eq.outputGain >= 0') && !sheets.includes('автокомпенсация ${headroom.autoGainDb'), 'EQ headroom UI must not present hypothetical automatic attenuation as applied gain');
assert.ok(sheets.includes('Контрфактическая АЧХ') && sheets.includes('withoutSelectedDb'), 'EQ graph must overlay the response with the selected band removed');
assert.ok(sheets.includes('rgba(255,176,64,.105)') && sheets.includes('встречные коррекции'), 'EQ graph must highlight frequency regions with opposing boosts and cuts');
assert.ok(sheets.includes('компенсация:') && sheets.includes('без B'), 'EQ hover inspector must expose cancellation and selected-band bypass comparison');
assert.ok(css.includes('.eq-graph-key') && css.includes('.eq-conflict-key'), 'EQ graph must explain the counterfactual curve and conflict-region overlay');

assert.ok(!playerUi.includes('windowControls') && !playerUi.includes('controlsParent') && !read('renderer/js/app.js').includes('window.api.windowControl'), 'renderer must not move HTML caption buttons into the full-player overlay');
assert.ok(read('main.js').includes("titleBarOverlay: { color: '#0a0a17', symbolColor: '#ffffff', height: 44 }"), 'Windows caption buttons must use Electron native titleBarOverlay hit testing');
assert.ok(read('main.js').includes("handle('window:theme'") && read('main.js').includes('win.setTitleBarOverlay({ color, symbolColor:'), 'native titlebar must support runtime theme color updates');
assert.ok(read('preload.js').includes("windowTheme: { set: call('window:theme') }"), 'renderer must update native titlebar through the isolated IPC bridge');
assert.ok(read('renderer/js/prefs.js').includes("getPropertyValue('--bg-top')") && read('renderer/js/prefs.js').includes('window.api.windowTheme?.set(hex)'), 'accent changes must derive and apply a matching native titlebar color');
assert.ok(read('renderer/js/prefs.js').includes("/^#[0-9a-f]{6}$/i.test(background)") && read('renderer/js/prefs.js').includes("? background : '#0a0a17'"), 'native titlebar color must be a valid dark hex blend of both active theme accents');
assert.ok(css.includes('body.win .topbar { padding-right:148px !important; }') && css.includes('body.win .full .ftop { min-height:44px; padding-right:148px !important; }'), 'main and full-player headers must reserve the native caption button area');
assert.ok(read('main.js').includes("handle('app:update:check'") && read('preload.js').includes('updates: { check:'), 'Windows settings must expose the update-check IPC bridge');
assert.ok(read('main/app-updater.js').includes('SHA-256') && read('main/app-updater.js').includes('pc-port-latest'), 'Windows updater must validate the rolling release and downloaded asset digest');

assert.ok(read('renderer/js/player-ui.js').includes("h('div.mini-seek-row'") && read('renderer/js/player-ui.js').includes("'aria-label': 'Позиция воспроизведения'"), 'wide mini-player must expose an accessible interactive seek slider');
assert.ok(read('renderer/js/player-ui.js').includes('const commitMiniSeek = (input)') && read('renderer/js/player-ui.js').includes('p.seek(d * clamp(value / 1000, 0, 1))') && read('renderer/js/player-ui.js').includes('!seeking'), 'mini seek must commit the selected position and avoid overwriting the drag preview');
assert.ok(read('renderer/style.css').includes('@media (max-width:999px) { .mini .mini-seek-row { display:none !important; }'), 'mini seek slider must stay hidden when the compact layout has insufficient space');

assert.ok(sheets.includes('const graphPoints = 1024') && sheets.includes('i / (graphPoints - 1)'), 'EQ response and phase graph must use a higher-resolution shared frequency grid');
assert.ok(sheets.includes('let graphRangeDb = 18') && sheets.includes('[6, 12, 18, 24]') && sheets.includes('graphScaleControl'), 'EQ graph must expose selectable ±6/12/18/24 dB response scales');
assert.ok(sheets.includes('const projectResponseY = (db, height, range = graphRangeDb)') && sheets.includes('lastDrawSignature = null') && sheets.includes('traceSmoothCurve(totalPath, totalDb, (db) => projectResponseY(db, H), W)'), 'changing the vertical scale must force a summed-response redraw through the shared dB-to-canvas projection without rebuilding cached DSP');
assert.ok(sheets.includes('clamp((0.5 - pt.y) * 2 * graphRangeDb, -EQ.maxGain, EQ.maxGain)') && sheets.includes('traceSmoothCurve(totalPath, totalDb, (db) => projectResponseY(db, H), W)') && sheets.includes('traceSmoothCurve(withoutPath, interaction.withoutSelectedDb, (db) => projectResponseY(db, H), W)'), 'summed and counterfactual EQ responses must share the selected dB-to-canvas projection');
assert.ok(sheets.includes('clamp(eq.gains[i], -graphRangeDb, graphRangeDb) / (2 * graphRangeDb)') && sheets.includes('const gain = clamp((0.5 - pt.y) * 2 * graphRangeDb, -EQ.maxGain, EQ.maxGain)'), 'EQ point hit testing and point creation must follow the zoomed graph coordinates');
assert.ok(css.includes('.eq-pro-sheet .eq-graph-scale') && css.includes('.eq-pro-sheet .eq-graph-scale .chip.on'), 'EQ response scale controls must be styled and show the active range');
assert.ok(sheets.includes('function traceSmoothCurve(ctx, values, yAt, width)') && sheets.includes('ctx.bezierCurveTo(cp1x, cp1y, cp2x, cp2y, x2, y2)') && sheets.includes('const low = Math.min(y1, y2), high = Math.max(y1, y2)') && sheets.includes('const curveYBuffers = new WeakMap()') && sheets.includes('let ys = curveYBuffers.get(ctx)') && sheets.includes('curveYBuffers.set(ctx, ys)') && sheets.includes('const curveGeometryBuffers = new WeakMap()') && sheets.includes('curveGeometryBuffers.set(ctx, geometry)') && sheets.includes('geometry.cp1xs[i]'), 'EQ, phase and spectrum traces must reuse cached shape-preserving cubic X geometry and Y scratch buffers without overshoot');
assert.ok(sheets.includes('const cacheKey = JSON.stringify([eq.enabled, eq.soloBand, eq.outputGain, selectedBand') && sheets.includes('if (cacheKey !== graphCacheKey || !graphSnapshot)') && sheets.includes('const { individualDb, totalDb, conflictSpans, activeBands, interaction } = graphSnapshot;'), 'EQ DSP response, phase, headroom and interaction analysis must be cached until EQ parameters change instead of recalculated on every animation frame');
assert.ok(sheets.indexOf('const issues = eq.enabled ? findResponseIssues') < sheets.indexOf('graphCacheKey = cacheKey'), 'response issue detection must run only when the cached EQ response is rebuilt');
assert.ok(sheets.includes('hoverIndex = null') && sheets.includes('c.beginPath(); c.moveTo(x, 0); c.lineTo(x, H); c.stroke()') && sheets.includes('const bandDb = graphSnapshot.interaction.bandDb[selectedBand][index]'), 'EQ graph hover must show a frequency crosshair with selected-band and total-response markers');

assert.ok(playerUi.includes('requestAnimationFrame(animateSeek)') && playerUi.includes('p.audio?.currentTime'), 'mini-player seek rendering must sample audio time at display frame cadence');
assert.ok(playerUi.includes("oncontextmenu: (e) => { e.preventDefault(); }") && playerUi.includes('if (e.button !== 0) { e.preventDefault(); return; }'), 'secondary mouse clicks must not interrupt or move the mini seek slider');
assert.ok(css.includes('body.win .scrim:has(> .eq-pro-sheet)') && css.includes('max-height:calc(100dvh - 68px)'), 'EQ sheet must reserve the native Windows caption-button region');
assert.ok(css.includes('background:#fff; border:0; box-shadow:0 0 0 3px rgba(var(--a-rgb),.18)'), 'mini seek thumb must not have a colored outline');
assert.ok(sheets.includes("canvas.addEventListener('contextmenu'") && sheets.includes("nearest.distance > 22") && sheets.includes('eq.resetBand(nearest.i)'), 'right-clicking an EQ graph point must reset only its nearest band');
assert.ok(sheets.includes("event.key === 'Home') { event.preventDefault(); eq.resetBand(i)") && sheets.includes("canvas.focus(); toast('Полоса B'"), 'keyboard and card reset actions must share the same per-band reset model');
assert.ok(css.includes('.eq-pro-sheet .band-toggle.band-reset:hover') && css.includes('.eq-pro-sheet .band-toggle.band-reset:focus-visible'), 'per-band reset control must have visible hover and keyboard-focus states');

assert.ok(sheets.includes("canvas.addEventListener('dblclick'") && sheets.includes("selectedBand = nearest.i; eq.resetBand(nearest.i)"), 'double-clicking a graph point must reset only that EQ band');
assert.ok(sheets.includes('Автоматическая компенсация отключена; рекомендация применяется только вручную.') && sheets.includes('Не заменяет true-peak анализ исходного аудио.'), 'headroom guidance must clearly distinguish diagnostics from automatic gain changes and disclose the true-peak limitation');

assert.ok(sheets.includes("A · сохранено") && sheets.includes("A · пусто") && sheets.includes("'Перезаписать A'") && sheets.includes("'Перезаписать B'"), 'A/B slots must clearly expose empty, saved and overwrite states');
assert.ok(sheets.includes("'aria-label': 'Загрузить сохранённое состояние A'") && sheets.includes("'aria-label': 'Сохранить текущие настройки в слот B'"), 'A/B controls must have descriptive accessible labels');

assert.ok(sheets.includes('const curveYBuffers = new WeakMap()') && sheets.includes('curveYBuffers.get(ctx)'), 'smooth spectrum traces must reuse typed-array scratch buffers instead of allocating every frame');
assert.ok(sheets.includes("const showQ = !['lowshelf', 'highshelf'].includes(eq.types[i])") && sheets.includes("['lowpass','High-cut · Low-pass'],['highpass','Low-cut · High-pass']") && !sheets.includes('lowCutButton') && !sheets.includes('highCutButton') && equalizer.includes('butterworthQ[this.slopes[i]][stage] * this.q[i]'), 'Low-cut and High-cut must be selectable and fully adjustable inside each band card, including slope, Q and gain');
assert.ok(sheets.includes('const spectrumContext = spectrumOverlay.getContext(\'2d\')') && sheets.includes('refreshSpectrumSize()') && sheets.includes('spectrumResizeObserver?.observe(spectrumOverlay)') && sheets.includes('const width = canvas.clientWidth, height = canvas.clientHeight') && !sheets.includes('spectrumOverlay.style.left ='), 'EQ spectrum overlay backing dimensions must use the graph canvas content box and remain CSS-aligned during sheet transforms');
assert.ok(sheets.includes('spectrumLevelToDbfs(v, spectrumSensitivityDb)') && sheets.includes('spectrumDbfsToY(') && sheets.includes('spectrumDbfsToY(spectrumLevelToDbfs(v, spectrumSensitivityDb), spectrumRangeDb, H)') && sheets.includes('const dbfs = -spectrumRangeDb * fraction') && !sheets.includes('spectrumDbfsToResponseY('), 'EQ spectrum dBFS values and labels must use an independent range rather than the EQ response scale');
assert.ok(equalizer.includes('spectrumLevelToDbfs') && equalizer.includes('spectrumDbfsToY') && equalizer.includes('rangeDb: this.rangeDb'), 'spectrum range projection must be independently tested and persisted by SpectrumModel');
assert.ok(sheets.includes('if (!spectrumGradient)') && sheets.includes('refreshSpectrumTheme()') && sheets.includes('spectrumThemeObserver?.observe'), 'EQ spectrum gradient and theme colors must be cached until size or theme changes');


assert.ok(sheets.includes('pendingGraphPointer = { clientX:event.clientX, clientY:event.clientY }') && sheets.includes('const processGraphPointer = () =>') && sheets.includes('if (pendingGraphPointer) measureEqStage(\'pointer\', processGraphPointer)'), 'EQ graph pointer input must be coalesced and processed at display-frame cadence instead of doing work for every raw pointer event');
assert.ok(sheets.includes('if (graphReadout.textContent !== readout) graphReadout.textContent = readout') && sheets.includes('const hoverContext = hoverOverlay.getContext(\'2d\')') && sheets.includes('refreshHoverOverlaySize()'), 'EQ hover readout must avoid redundant DOM writes and reuse cached overlay context and geometry');
assert.ok(sheets.includes('hoverReadoutSnapshot !== graphSnapshot') && sheets.includes('hoverReadoutIndex !== index') && sheets.includes("measureEqStage('pointer', processGraphPointer)"), 'EQ hover readout must cache repeated frequency samples and profile pointer processing separately from canvas drawing');
assert.ok(sheets.includes('const pt = graphValues(pointer)') && sheets.includes('const graphContentRect = ()') && sheets.includes('borderLeftWidth') && sheets.includes('paddingLeft') && !sheets.includes('graphCssLeft') && sheets.includes("window.addEventListener('resize', handleGraphWindowResize") && sheets.includes("window.visualViewport?.addEventListener('resize', handleGraphWindowResize"), 'EQ pointer input must use live fractional content bounds, exclude borders and padding, and refresh after window/viewport resizes');
assert.ok(sheets.includes('individualDb:interaction.bandDb') && sheets.includes('totalDb:interaction.totalDb') && sheets.includes('traceSmoothCurve(strokePath, responseDb') && sheets.includes('c.stroke(cachedPath.stroke)') && sheets.includes('traceSmoothCurve(totalPath, totalDb') && !sheets.includes('const individualDb = individual.map') && !sheets.includes('const totalDb = new Float32Array(graphPoints)'), 'EQ graph must render cached dB curve samples from the DSP interaction snapshot without redundant logarithm buffers');
assert.ok(sheets.includes('const conflictSpans = []') && sheets.includes('for (const [start, end] of conflictSpans)'), 'EQ graph must merge adjacent conflict samples into spans instead of issuing one canvas fill operation per sample');
assert.ok(sheets.includes('getGraphGrid(canvasWidth, H, d)') && sheets.includes('graphGridKey = key') && sheets.includes('graphGridCanvas.getContext') && sheets.includes('const graphValues = (event) =>') && sheets.includes('const rect = canvas.getBoundingClientRect()') && sheets.includes('canvas.clientWidth') && !sheets.includes('canvas.clientWidth - 28'), 'EQ graph must cache its static grid and map the full-width plot without artificial side insets');
assert.ok(css.includes('clamp(150px, calc(14px + var(--mini-h, 50px) + 0px), 280px)'), 'playlist editbar must use the requested vertical position');
assert.ok(sheets.includes('Полная автодиагностика · 20 с') && read('renderer/js/performance.js').includes('automaticScroll') && read('renderer/js/performance.js').includes('domLayout') && read('renderer/js/performance.js').includes('imageDecode') && read('renderer/js/performance.js').includes('eqResponseAnalysis') && read('renderer/js/app.js').includes("registerAppPerformanceProbe('libraryRender'") && read('renderer/js/app.js').includes("registerAppPerformanceProbe('miniPlayerUpdate'") && read('renderer/js/app.js').includes("registerAppPerformanceProbe('fullPlayerOpenClose'") && read('renderer/js/performance.js').includes('probeResults') && !read('renderer/js/performance.js').includes('spectrum.configure({resolution:32768'), 'performance diagnostics must run full staged UI and EQ workloads, not scrolling only');
assert.ok(views.includes('dl-complete') && css.includes('.dlpanel .dl-complete') && !views.includes('btn.dashed.green'), 'download completion state must use the active theme accent, not green');
assert.ok(css.includes('backdrop-filter: blur(10px) saturate(1.16)'), 'editbar must use restrained optimized glass');
assert.ok(sheets.includes('const nextGradientKey = W + \' :\' + colorA + \' :\' + colorB') || sheets.includes('const nextGradientKey = W + \':\' + colorA + \':\' + colorB'), 'EQ graph accent gradient must be reused until width or theme colors change');
assert.ok(sheets.includes('i === 0 ? stepX / 6 : stepX / 3') && sheets.includes('i === count - 2 ? stepX / 6 : stepX / 3'), 'smooth EQ curves must retain endpoint-aware cubic geometry with constant-time uniform-spacing control points');
assert.ok(sheets.includes('const bandCurvePaths = new Array(eq.gains.length)') && sheets.includes('new Path2D(strokePath)') && sheets.includes('c.stroke(cachedPath.stroke)'), 'unchanged individual EQ band curves must reuse their full-resolution cached Canvas paths while another band is edited');
assert.ok(sheets.includes('graphSnapshot.responsePaths') && sheets.includes('c.stroke(responsePaths.totalPath)') && sheets.includes('c.stroke(responsePaths.withoutPath)'), 'aggregate and counterfactual EQ curves must reuse cached 1024-point paths for the current response snapshot');
assert.ok(sheets.includes('const buildPresetList = () =>') && sheets.includes('eq.saveUserPreset(p.name)') && sheets.includes('presetListEl.replaceWith(next)'), 'user presets must be overwritable and the visible preset list must refresh in place after additions or deletions');
assert.ok(sheets.includes('eq.freqs[band], eq.gains[band], eq.q[band], eq.types[band], eq.slopes[band], eq.bypassed[band]') && sheets.includes('cachedPath.key !== pathKey'), 'individual EQ path cache must invalidate when the band DSP parameters, bypass/solo state, range or graph geometry changes');

const downloads = fs.readFileSync(new URL('../renderer/js/downloads.js', import.meta.url), 'utf8');
assert.ok(views.includes("label: 'Скачать'") && views.includes('ctx.dl.startTrack(pid, t.id)'), 'each downloadable track must expose an individual download action');
assert.ok(downloads.includes('startTrack(pid, trackId)') && downloads.includes('this.start(pid, [trackId])'), 'download manager must support single-track jobs');
assert.ok(sheets.includes('api().updates.status()') && sheets.includes('updateReady = Boolean(u.v.ready'), 'settings must restore downloaded updater state when reopened');

assert.ok(sheets.includes("['bandpass','Band-pass']") && sheets.includes("const bandPass = eq.types[i] === 'bandpass'") && sheets.includes('gain.hidden = gainless'), 'band-pass filter must expose its type while hiding inapplicable gain controls');
assert.ok(equalizer.includes("'bandpass'") && equalizer.includes('const BAND_TYPES'), 'EQ model must accept band-pass as a persisted filter type');

assert.ok(sheets.includes("h('div.gh', 'ДИАПАЗОН ШКАЛЫ DBFS')") && sheets.includes('fontWeight:800') && sheets.includes('`Диапазон шкалы dBFS · ${label}`') && !sheets.includes("h('div.gh', 'Диапазон шкалы dBFS')"), 'the three player dBFS sliders must share one titled settings group with bold values');
assert.ok(sheets.includes(".eq-spectrum-control-range") && css.includes('.eq-spectrum-control-range > span { color:var(--text); font-weight:800; }') && css.includes('.eq-spectrum-control output { color:var(--text); font-weight:800;'), 'EQ analyzer dBFS setting label and current value must be visually emphasized');
assert.ok(sheets.includes('qToOctaves(EQ.minQ) - qToOctaves(eq.q[i])') && sheets.includes('octavesToQ(width)') && sheets.includes('qToOctaves(eq.q[i]).toFixed(2)'), 'EQ Q control must expose and directly control octave bandwidth without changing the underlying Q DSP parameter');

assert.ok(sheets.includes('startAppPerformanceCapture(20000)') && sheets.includes('Производительность приложения') && sheets.includes('framesOver50Ms') && sheets.includes('longTaskCount') && sheets.includes('scrollIntervalP95Ms'), 'settings must expose an on-demand app-wide performance capture with frame, long-task and scroll metrics');
assert.ok(app.includes("recordAppTiming('libraryRender'") && playerUi.includes("recordAppTiming('fullPlayerFirstPaint'"), 'library rendering and full-player first paint must be measured during performance capture');
assert.ok(css.includes('scroll-behavior: auto;') && !css.includes('scroll-behavior: smooth;'), 'native content scrolling must not be animated by CSS smooth-scroll interpolation');
assert.ok(!/\.trow(?:\.cur)?\s*\{[^}]*backdrop-filter\s*:/.test(css), 'track rows must not create per-row backdrop-filter compositing layers during scrolling');
assert.ok((css.match(/\.mini\s*\{[^}]*backdrop-filter:\s*blur\((?:1[0-8]|[0-9])px\)/g) || []).length >= 1, 'mini-player glass blur must stay within a lightweight compositing budget');
assert.ok(playerUi.includes('lastMiniElapsed') && playerUi.includes('lastMiniDuration') && playerUi.includes('lastMiniSeekValue'), 'mini-player time labels and seek slider must skip redundant DOM writes during animation frames');
assert.ok(playerUi.includes('ensureSeekAnimation') && playerUi.includes('if (!p.isPlaying || document.hidden) return;'), 'mini-player seek animation must stop its frame loop while playback is paused or the document is hidden');
assert.ok(playerUi.includes('prog.style.transform = `scaleX(') && !playerUi.includes('prog.style.width ='), 'mini-player progress must use a composited transform rather than per-frame layout width changes');
assert.ok(prefs.includes("getPropertyValue('--bg-top')") && prefs.includes("'#0a0a17'") && main.includes("titleBarOverlay: { color: '#0a0a17'"), 'native titlebar must match the renderer top background instead of using a darker independent shade');
assert.ok(sheets.includes("['allpass','All-pass']") && sheets.includes("eq.types[i] === 'allpass'") && sheets.includes("['bandpass','allpass'].includes(eq.types[i])"), 'All-pass must be available as a gainless EQ filter and update its controls dynamically');

assert.ok(playback.includes("const LISTENING_STATS_KEY = 'player.listeningStats.v1'") && playback.includes('day.trackCount += 1') && playback.includes('day.listeningSeconds += el') && playback.includes('this.weeklyTrackCount = recentDays.reduce'), 'weekly play counts and listening time must use durable daily aggregates rather than the capped 200-item recent history');
assert.ok(playback.includes('this.history = this.history.slice(-200)') && playback.includes('persistStats()'), 'recent listening history may remain bounded while aggregate statistics are persisted separately');

assert.ok(equalizer.includes("format: 'playlist-player-eq', version: 1") && equalizer.includes('importSettingsJSON(raw)') && equalizer.includes('source.freqs.some') && equalizer.includes('source.types.some'), 'EQ JSON import must validate the versioned schema and all band parameters before applying');
assert.ok(sheets.includes('eq.exportSettingsJSON()') && sheets.includes('eq.importSettingsJSON(raw)') && sheets.includes("'Экспорт JSON'") && sheets.includes("'Импорт JSON'"), 'EQ workbench must provide JSON settings export and validated import actions');

assert.ok(/setBandParams\(i, values = \{\}\)[\s\S]*?this\.save\(\);[\s\S]*?return true;/.test(equalizer), 'EQ model must batch frequency, gain and Q updates into one persistence, DSP and notification pass');
assert.ok(sheets.includes("eq.setBandParams(dragBand, { q:octavesToQ(halfOctaves * 2) })") && sheets.includes('eq.setBandParams(dragBand, values)'), 'all graph drag modes must commit at most one atomic model update per animation frame');
assert.ok(!sheets.includes("eq.setFreq(dragBand, EQ.minF * Math.pow(EQ.maxF / EQ.minF, pt.x))"), 'graph pointer processing must not independently persist frequency and gain changes');

assert.ok(sheets.includes("h('div.tiny.muted.dbfs-range-note'") && !sheets.includes("h('div.tiny.muted', 'Диапазон шкалы dBFS для каждого спектра настраивается независимо.')"), 'the dBFS helper note must only be rendered in the dBFS range group');
assert.ok(css.includes('.group > .dbfs-range-note { padding: 0 16px;'), 'the dBFS explanatory note must have horizontal inset');
assert.ok(playback.includes('preFastAn.fftSize = 2048') && playback.includes('fastAn.fftSize = 2048') && playback.includes('attach(preAn, ctx.sampleRate, preFastAn)'), 'high-resolution FFT must be paired with short-window transient analyzers');


const appearancePrefs = read('renderer/js/prefs.js');
const appearanceCss = read('renderer/style.css');
const appearanceSheets = read('renderer/js/sheets.js');
assert.match(appearancePrefs, /app\.appearanceTheme/);
assert.match(appearancePrefs, /classic:.*Исходная/);
assert.match(appearancePrefs, /graphite:.*Graphite Dark/);
assert.match(appearancePrefs, /light:.*Soft Light/);
assert.match(appearancePrefs, /dataset\.appearance/);
assert.match(appearanceCss, /data-appearance="classic"/);
assert.match(appearanceCss, /data-appearance="graphite"/);
assert.match(appearanceCss, /data-appearance="light"/);
assert.match(appearanceSheets, /appearanceSwatches/);
assert.match(appearanceCss, /\.sw i\s*\{[^}]*border-radius:\s*50%[^}]*clip-path:\s*circle\(50%\)[^}]*overflow:\s*hidden/s, 'accent color swatches must clip their gradient to a fully filled circle');
assert.match(appearanceCss, /\.sw i\s*\{[^}]*background-clip:\s*border-box/s, 'accent color gradients must paint the complete circular swatch surface');
const desktopPackage = JSON.parse(read('package.json'));
const desktopLock = JSON.parse(read('package-lock.json'));
assert.equal(desktopPackage.version, desktopLock.version, 'package and lockfile versions must stay synchronized');
assert.equal(desktopPackage.version, desktopLock.packages[''].version, 'root lockfile package version must match the app version');
console.log('Appearance theme contract checks passed.');
