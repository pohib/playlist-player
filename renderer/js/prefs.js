// Настройки (аналог @AppStorage/UserDefaults) + акцентные темы
import { emitter } from './util.js';

export const ACCENTS = {
  default: { title: 'По умолчанию', a: [255, 77, 143], b: [120, 97, 255] },
  pink: { title: 'Розовый', a: [255, 61, 140], b: [194, 64, 219] },
  violet: { title: 'Фиолетовый', a: [158, 92, 255], b: [89, 79, 235] },
  blue: { title: 'Синий', a: [56, 148, 255], b: [56, 209, 235] },
  mint: { title: 'Мятный', a: [51, 209, 168], b: [61, 168, 240] },
};
const DEFAULTS = {
  'app.accentTheme': 'default', 'app.coverAnimation.enabled': true,
  'app.spectrum.playlist.enabled': false, 'app.spectrum.mini.enabled': false, 'app.spectrum.full.enabled': true,
  'app.listening.recent.enabled': false, 'app.listening.stats.enabled': false, 'player.volume': 1,
};
const ev = emitter();
export const prefs = {
  get(k) { try { const v = localStorage.getItem(k); return v == null ? DEFAULTS[k] : JSON.parse(v); } catch { return DEFAULTS[k]; } },
  set(k, v) { try { localStorage.setItem(k, JSON.stringify(v)); } catch {} ev.emit('change', k, v); if (k === 'app.accentTheme') applyAccent(); },
  on: ev.on,
};
export function applyAccent() {
  const t = ACCENTS[prefs.get('app.accentTheme')] || ACCENTS.default; const r = document.documentElement.style;
  r.setProperty('--a-rgb', t.a.join(',')); r.setProperty('--b-rgb', t.b.join(','));
  r.setProperty('--a', `rgb(${t.a})`); r.setProperty('--b', `rgb(${t.b})`);
  // Native titleBarOverlay accepts a solid color, so use a dark weighted blend
  // of the current accent pair rather than the renderer's CSS gradient.
  const base = [18, 15, 37];
  const titlebar = base.map((v, i) => Math.round(v * .80 + t.a[i] * .10 + t.b[i] * .10));
  const hex = '#' + titlebar.map((v) => v.toString(16).padStart(2, '0')).join('');
  if (window.api?.platform === 'win32') window.api.windowTheme?.set(hex).catch((error) => console.warn('[theme] titlebar color update failed:', error));
}
