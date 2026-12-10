// Общие компоненты: обложки, спектр, строка трека
import { h, gradientFor, formatTime } from './util.js';
import { icon } from './icons.js';
import { coverSrc, fileUrl } from './media.js';
import { isPlayable, isOfflineTrack } from './store.js';
import { prefs } from './prefs.js';
import { BARS, spectrumLevelToDbfs, spectrumDbfsToMeterHeight } from './eq.js';

// ---------- обложки ----------
export function placeholder(seed, size) {
  return h('div.cover', { style: { background: gradientFor(seed), width: '100%', height: '100%' } }, icon('music', Math.max(14, Math.round(size * 0.36))));
}
/** Обложка трека: картинка (file/https) c мягким откатом на градиент. */
export function trackCover(track, size, radius) {
  const box = h('div.cover', { style: { width: size + 'px', height: size + 'px', borderRadius: radius + 'px', background: gradientFor(track.artist + track.title) } }, icon('music', Math.round(size * 0.36)));
  const src = coverSrc(track);
  if (src) { const img = h('img', { src, loading: 'lazy', draggable: 'false' }); img.onerror = () => img.remove(); box.append(img); }
  return box;
}
export function fillCover(track, rel = 0.2) {
  const box = h('div.cover', { style: { width: '100%', height: '100%', background: gradientFor(track.artist + track.title) } }, icon('music', 28));
  const src = coverSrc(track); if (src) { const img = h('img', { src, draggable: 'false', loading: 'lazy' }); img.onerror = () => img.remove(); box.append(img); } return box;
}
export function playlistCover(p) {
  if (p.customCover) { const u = fileUrl(p.customCover); if (u) return h('div.cover', { style: { width: '100%', height: '100%' } }, h('img', { src: u, draggable: 'false' })); }
  if (p.coverURL) { const img = h('img', { src: p.coverURL, draggable: 'false', loading: 'lazy' }); img.onerror = () => img.remove(); return h('div.cover', { style: { width: '100%', height: '100%' } }, img); }
  const withArt = []; const seen = new Set();
  for (const t of p.tracks) { const s = coverSrc(t); if (s && !seen.has(s)) { seen.add(s); withArt.push(t); if (withArt.length === 4) break; } }
  if (withArt.length >= 4) return h('div.quad', withArt.map((t) => h('div', { style: { aspectRatio: '1', position: 'relative' } }, fillCover(t))));
  if (withArt.length) return fillCover(withArt[0]);
  return placeholder(p.title, 120);
}

/** Анимированная обложка «Сейчас играет». */
export function animatedCover(track, playing, radius) {
  const el = h('div.acover' + (playing ? '.playing' : ''), { style: { borderRadius: radius } }, h('div', { style: { position: 'absolute', inset: 0, borderRadius: 'inherit', overflow: 'hidden' } }, fillCover(track)), h('div.sheen'), h('div.ring'));
  return el;
}

// ---------- спектр ----------
const canvases = new Set(); let loopOn = false; let spectrumSrc = null;
const SPECTRUM_RANGE_PREFS = { mini:'app.spectrum.range.mini', full:'app.spectrum.range.full', playlist:'app.spectrum.range.playlist' };
prefs.on('change', (key, value) => {
  const surface = Object.keys(SPECTRUM_RANGE_PREFS).find((name) => SPECTRUM_RANGE_PREFS[name] === key);
  if (!surface) return;
  const rangeDb = Math.max(24, Math.min(192, Number(value) || 96));
  for (const canvas of canvases) if (canvas.surface === surface) canvas.rangeDb = rangeDb;
});
export function bindSpectrum(player) { spectrumSrc = player; }
function loop() {
  if (!canvases.size) { loopOn = false; return; }
  const now = performance.now(); const sp = spectrumSrc.spectrum; sp.update(now); spectrumSrc.preEqSpectrum?.update(now);
  for (const c of canvases) { if (!c.el.isConnected) { canvases.delete(c); continue; } draw(c); }
  requestAnimationFrame(loop);
}
function draw(c) {
  const { el, ctx } = c; const r = el.getBoundingClientRect(); const dpr = devicePixelRatio || 1; const w = Math.round(r.width * dpr), hh = Math.round(r.height * dpr);
  if (!w || !hh) return; if (el.width !== w || el.height !== hh) { el.width = w; el.height = hh; }
  ctx.clearRect(0, 0, w, hh);
  const bars = spectrumSrc.spectrum.bars, peaks = spectrumSrc.spectrum.peaks;
  const sensitivityDb = spectrumSrc.spectrum.sensitivityDb ?? 0;
  // All player spectrum surfaces use the same focused -96..0 dBFS window.
  // This keeps the mini, full player and playlist rows visually comparable.
  const displayRangeDb = c.rangeDb ?? 96;
  const heightFor = (level) => spectrumDbfsToMeterHeight(spectrumLevelToDbfs(level, sensitivityDb), displayRangeDb);
  // Fewer visible bars on narrow canvases prevent negative widths during window resizing.
  const count = Math.max(1, Math.min(BARS, Math.floor(w / Math.max(2, 2 * dpr))));
  const gap = Math.min(1.25 * dpr, w / (count * 3));
  const bw = Math.max(0.5, (w - gap * (count - 1)) / count);
  const radius = Math.max(0, Math.min(bw / 2, 3 * dpr));
  const styles = getComputedStyle(document.documentElement);
  const a = styles.getPropertyValue('--a-rgb').trim() || '255,77,143';
  const b = styles.getPropertyValue('--b-rgb').trim() || '120,97,255';
  // Animate a multi-stop gradient between both colors defined by the active theme.
  const phase = (performance.now() * 0.000035) % 1;
  const g = ctx.createLinearGradient(-w * phase, hh, w * (1 - phase), 0);
  g.addColorStop(0, 'rgba(' + b + ',.94)');
  g.addColorStop(.28, 'rgba(' + a + ',.98)');
  g.addColorStop(.52, 'rgba(' + b + ',.96)');
  g.addColorStop(.76, 'rgba(' + a + ',.92)');
  g.addColorStop(1, 'rgba(' + b + ',.94)');
  ctx.fillStyle = g;
  ctx.shadowColor = 'rgba(0,0,0,.62)'; ctx.shadowBlur = 3 * dpr;
  for (let i = 0; i < count; i++) {
    const source = Math.min(BARS - 1, Math.floor((i + 0.5) * BARS / count));
    const bh = Math.max(4 * dpr, heightFor(bars[source]) * hh), x = i * (bw + gap);
    ctx.beginPath();
    if (ctx.roundRect) ctx.roundRect(x, hh - bh, bw, bh, Math.min(radius, Math.max(0, bh / 2)));
    else ctx.rect(x, hh - bh, bw, bh);
    ctx.fill();
  }
  ctx.shadowBlur = 0; ctx.fillStyle = 'rgba(255,255,255,.98)';
  for (let i = 0; i < count; i++) {
    const source = Math.min(BARS - 1, Math.floor((i + 0.5) * BARS / count));
    const x = i * (bw + gap), peakLevel = heightFor(peaks[source]);
    if (peakLevel > 0.015) {
      const py = Math.max(0, hh - Math.max(4 * dpr, peakLevel * hh) - 2 * dpr);
      ctx.fillRect(x, py, bw, Math.max(1.25 * dpr, 1));
    }
  }
}
export function spectrumCanvas(cls = '', surface = 'mini') {
  const target = Object.hasOwn(SPECTRUM_RANGE_PREFS, surface) ? surface : 'mini';
  const el = h('canvas.spec' + (cls ? '.' + cls : ''));
  canvases.add({ el, ctx: el.getContext('2d'), surface:target, rangeDb:prefs.get(SPECTRUM_RANGE_PREFS[target]) || 96 });
  if (!loopOn) { loopOn = true; requestAnimationFrame(loop); }
  return el;
}

// ---------- строка трека ----------
export function eqBars(paused) { return h('span.eqbars' + (paused ? '.paused' : ''), h('i'), h('i'), h('i')); }

/**
 * opts: { player, lib, playlistId, spectrum, onPlay, onMenu, edit: {selected, onToggle, drag}, subtitle }
 */
export function trackRow(track, opts) {
  const { player, lib } = opts; const cur = player.currentTrack?.id === track.id; const playing = cur && player.isPlaying;
  const row = h('div.trow' + (cur ? '.cur' : '') + (playing ? '.pl' : '') + (!isPlayable(track) ? '.nofile' : ''), { 'data-id': track.id, oncontextmenu: (e) => { e.preventDefault(); opts.onMenu?.(e, track); } });
  if (cur) row.append(h('div.glow'));
  if (opts.spectrum && cur) { row.append(spectrumCanvas('spec', 'playlist'), h('div.veil')); }
  const edit = opts.edit;
  if (edit) {
    if (edit.drag) { const g = h('span.grip', { draggable: 'true' }, icon('grip', 16)); g.addEventListener('dragstart', (e) => { row.classList.add('dragging'); e.dataTransfer.setData('text/track', track.id); e.dataTransfer.effectAllowed = 'move'; edit.drag.start?.(track.id); });
      g.addEventListener('dragend', () => row.classList.remove('dragging')); row.append(g);
      row.addEventListener('dragover', (e) => { if (e.dataTransfer.types.includes('text/track')) { e.preventDefault(); row.classList.add('dragover'); } });
      row.addEventListener('dragleave', () => row.classList.remove('dragover'));
      row.addEventListener('drop', (e) => { e.preventDefault(); row.classList.remove('dragover'); edit.drag.drop?.(e.dataTransfer.getData('text/track'), track.id); }); }
    row.append(h('span.chk' + (edit.selected ? '.on' : ''), icon(edit.selected ? 'check-fill' : 'circle', 22)));
  }
  row.append(trackCover(track, 46, 8));
  const tags = [];
  if (!isPlayable(track)) tags.push(h('span.tag.orange', icon('warn', 10), 'Нет источника звука'));
  else if (isOfflineTrack(track)) tags.push(h('span.tag.acc', icon('dl-circle', 10), 'Офлайн'));
  row.append(h('div.info', h('div.tt' + (playing ? '.gtext' : ''), track.title), h('div.ta', track.artist), ...tags));
  const right = h('div.right');
  if (cur) right.append(eqBars(!playing));
  right.append(h('span.dur', track.duration > 0 ? formatTime(track.duration) : '—:—'));
  if (!edit) right.append(h('button.more', { title: 'Действия', onclick: (e) => { e.stopPropagation(); opts.onMenu?.(e, track, e.currentTarget); } }, icon('dots', 18)));
  row.append(right);
  row.addEventListener('click', (e) => { if (edit) edit.onToggle?.(track.id); else opts.onPlay?.(track); });
  row.style.cursor = 'pointer'; row._state = `${cur}|${playing}`; row._rebuild = () => trackRow(track, opts);
  return row;
}
