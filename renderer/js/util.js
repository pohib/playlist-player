// Общие хелперы renderer-а
export const uuid = () => (crypto.randomUUID ? crypto.randomUUID() : 'xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx'.replace(/[xy]/g, (c) => { const r = Math.random() * 16 | 0; return (c === 'x' ? r : (r & 3 | 8)).toString(16); }));

/** Мини-hyperscript: h('div.card#id', {onclick, class, style}, ...children) */
export function h(tag, props, ...kids) {
  const m = /^([a-z0-9-]*)((?:[.#][\w-]+)*)$/i.exec(tag) || [];
  const el = document.createElement(m[1] || 'div');
  for (const part of (m[2] || '').match(/[.#][\w-]+/g) || []) part[0] === '.' ? el.classList.add(part.slice(1)) : (el.id = part.slice(1));
  if (props && (typeof props !== 'object' || props.nodeType || Array.isArray(props))) { kids.unshift(props); props = null; }
  for (const [k, v] of Object.entries(props || {})) {
    if (v == null || v === false) continue;
    if (k === 'class') v.split(' ').filter(Boolean).forEach((c) => el.classList.add(c));
    else if (k === 'style' && typeof v === 'object') Object.assign(el.style, v);
    else if (k === 'html') el.innerHTML = v;
    else if (k.startsWith('on')) el.addEventListener(k.slice(2).toLowerCase(), v);
    else if (k === 'value' || k === 'checked' || k === 'disabled') el[k] = v;
    else el.setAttribute(k, v === true ? '' : v);
  }
  const add = (c) => { if (c == null || c === false) return; if (Array.isArray(c)) return c.forEach(add); el.append(c.nodeType ? c : document.createTextNode(String(c))); };
  kids.forEach(add);
  return el;
}

export const $ = (sel, root = document) => root.querySelector(sel);
export const clamp = (v, a, b) => Math.min(b, Math.max(a, v));

export function formatTime(s) {
  if (!Number.isFinite(s) || s < 0) return '0:00';
  const t = Math.floor(s); return `${Math.floor(t / 60)}:${String(t % 60).padStart(2, '0')}`;
}
export function formatDuration(sec) {
  const h = Math.floor(sec / 3600), m = Math.floor((sec % 3600) / 60);
  return h > 0 ? `${h} ч ${m} мин` : `${Math.max(m, 1)} мин`;
}
export function trackWord(n) {
  const a = n % 10, b = n % 100;
  if (a === 1 && b !== 11) return 'трек';
  if (a >= 2 && a <= 4 && !(b >= 12 && b <= 14)) return 'трека';
  return 'треков';
}

/** Детерминированный градиент по строке (аналог Theme.gradient(for:)): FNV-1a 64 бит. */
export function gradientFor(seed) {
  let hsh = 1469598103934665603n;
  for (const b of new TextEncoder().encode(seed)) { hsh = BigInt.asUintN(64, (hsh ^ BigInt(b)) * 1099511628211n); }
  const h1 = Number(hsh % 360n), h2 = Number((hsh / 360n) % 360n);
  const hsb = (h, s, b) => { const l = b * (1 - s / 2); const sl = l === 0 || l === 1 ? 0 : (b - l) / Math.min(l, 1 - l); return `hsl(${h} ${(sl * 100).toFixed(1)}% ${(l * 100).toFixed(1)}%)`; };
  return `linear-gradient(135deg, ${hsb(h1, 0.65, 0.85)}, ${hsb(h2, 0.70, 0.50)})`;
}

export function debounce(fn, ms) { let t; return (...a) => { clearTimeout(t); t = setTimeout(() => fn(...a), ms); }; }

export function emitter() {
  const m = new Map();
  return { on(ev, fn) { (m.get(ev) || m.set(ev, new Set()).get(ev)).add(fn); return () => m.get(ev).delete(fn); },
    emit(ev, ...a) { m.get(ev)?.forEach((f) => { try { f(...a); } catch (e) { console.error(e); } }); } };
}

/** IPC-обёртка: бросает Error с понятным текстом. */
export async function unwrap(p) { const r = await p; if (!r.ok) throw new Error(r.error || 'Ошибка'); return r.v; }

export const fileTitle = (p) => p.split(/[\\/]/).pop();
