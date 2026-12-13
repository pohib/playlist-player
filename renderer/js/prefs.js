// Настройки (аналог @AppStorage/UserDefaults) + акцентные темы
import { emitter } from './util.js';

export const ACCENTS = {
  default: { title: 'По умолчанию', a: [255, 77, 143], b: [120, 97, 255] },
  pink: { title: 'Розовый', a: [255, 61, 140], b: [194, 64, 219] },
  violet: { title: 'Фиолетовый', a: [158, 92, 255], b: [89, 79, 235] },
  blue: { title: 'Синий', a: [56, 148, 255], b: [56, 209, 235] },
  mint: { title: 'Мятный', a: [51, 209, 168], b: [61, 168, 240] },
};
export const ACCENT_VARIANTS = {
  classic: ACCENTS,
  graphite: {
    default: { title: 'По умолчанию', a: [242, 166, 90], b: [240, 108, 108] },
    pink: { title: 'Розовый', a: [240, 90, 157], b: [200, 75, 143] },
    violet: { title: 'Фиолетовый', a: [167, 139, 250], b: [124, 108, 231] },
    blue: { title: 'Синий', a: [86, 180, 233], b: [61, 131, 216] },
    mint: { title: 'Мятный', a: [85, 207, 163], b: [43, 157, 143] },
  },
  light: {
    default: { title: 'По умолчанию', a: [217, 119, 6], b: [234, 88, 12] },
    pink: { title: 'Розовый', a: [219, 39, 119], b: [190, 24, 93] },
    violet: { title: 'Фиолетовый', a: [124, 58, 237], b: [91, 33, 182] },
    blue: { title: 'Синий', a: [37, 99, 235], b: [14, 165, 233] },
    mint: { title: 'Мятный', a: [5, 150, 105], b: [15, 118, 110] },
  },
};
export function getAccentPalette(appearance = prefs.get('app.appearanceTheme'), accent = prefs.get('app.accentTheme')) {
  return (ACCENT_VARIANTS[appearance] || ACCENT_VARIANTS.classic)[accent] || ACCENTS.default;
}
const DEFAULTS = {
  'app.accentTheme': 'default', 'app.appearanceTheme': 'classic', 'app.coverAnimation.enabled': true,
  'app.spectrum.playlist.enabled': false, 'app.spectrum.mini.enabled': false, 'app.spectrum.full.enabled': true,
  'app.listening.recent.enabled': false, 'app.listening.stats.enabled': false, 'player.volume': 1,
};
const ev = emitter();
export const prefs = {
  get(k) { try { const v = localStorage.getItem(k); return v == null ? DEFAULTS[k] : JSON.parse(v); } catch { return DEFAULTS[k]; } },
  set(k, v) { try { localStorage.setItem(k, JSON.stringify(v)); } catch {} ev.emit('change', k, v); if (k === 'app.accentTheme' || k === 'app.appearanceTheme') applyAccent(); },
  on: ev.on,
};
export const APPEARANCES = {
  classic: { title: 'Исходная', background: 'linear-gradient(145deg, #0a0a17 0%, #21123d 100%)', swatch: 'linear-gradient(135deg, #0a0a17 0%, #21123d 60%, #ff4d8f 100%)' },
  graphite: { title: 'Graphite Dark', background: 'linear-gradient(145deg, #17191d 0%, #202127 48%, #29232b 100%)', swatch: 'linear-gradient(135deg, #17191d 0%, #37313b 58%, #b17d91 100%)' },
  light: { title: 'Soft Light', background: 'linear-gradient(145deg, #f8f3ed 0%, #eee8e5 48%, #e8e4ef 100%)', swatch: 'linear-gradient(135deg, #fff8ef 0%, #e9d8d2 55%, #c9c2dc 100%)' },
};
export function applyAppearance() {
  const appearance = APPEARANCES[prefs.get('app.appearanceTheme')] ? prefs.get('app.appearanceTheme') : 'classic';
  document.documentElement.dataset.appearance = appearance;
}
export function applyAccent() {
  const t = getAccentPalette(); const r = document.documentElement.style;
  applyAppearance();
  r.setProperty('--a-rgb', t.a.join(',')); r.setProperty('--b-rgb', t.b.join(','));
  r.setProperty('--a', `rgb(${t.a})`); r.setProperty('--b', `rgb(${t.b})`);
  // Match the native Windows caption area to the exact top background color.
  const background = getComputedStyle(document.documentElement).getPropertyValue('--bg-top').trim();
  const hex = /^#[0-9a-f]{6}$/i.test(background) ? background : '#0a0a17';
  if (window.api?.platform === 'win32') window.api.windowTheme?.set(hex).catch((error) => console.warn('[theme] titlebar color update failed:', error));
}
