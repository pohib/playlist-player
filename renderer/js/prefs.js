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
    default: { title: 'По умолчанию', a: [242, 124, 169], b: [181, 139, 223] },
    pink: { title: 'Розовый', a: [255, 120, 173], b: [217, 138, 199] },
    violet: { title: 'Фиолетовый', a: [182, 154, 255], b: [143, 140, 242] },
    blue: { title: 'Синий', a: [120, 183, 255], b: [115, 217, 232] },
    mint: { title: 'Мятный', a: [105, 215, 182], b: [131, 191, 233] },
  },
  light: {
    default: { title: 'По умолчанию', a: [204, 71, 123], b: [101, 86, 200] },
    pink: { title: 'Розовый', a: [199, 52, 112], b: [155, 65, 157] },
    violet: { title: 'Фиолетовый', a: [112, 67, 199], b: [77, 86, 189] },
    blue: { title: 'Синий', a: [40, 111, 202], b: [22, 139, 175] },
    mint: { title: 'Мятный', a: [22, 134, 107], b: [38, 125, 169] },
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
