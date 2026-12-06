// Базовые UI-примитивы: шиты, меню, тосты, диалоги
import { h, $ } from './util.js';
import { icon } from './icons.js';

const stack = [];
const syncSheetVisibility = () => document.body.classList.toggle('modal-sheet-open', stack.length > 0);
export function sheet({ title = '', left, right, size = '', flush = false, body, onClose } = {}) {
  const scrim = h('div.scrim');
  const box = h(`div.sheet${size ? '.' + size : ''}`);
  const close = () => { const i = stack.indexOf(api); if (i >= 0) stack.splice(i, 1); scrim.remove(); syncSheetVisibility(); onClose?.(); };
  const api = { el: box, close, scrim, setBody(n) { bodyEl.replaceChildren(...[].concat(n)); }, bodyEl: null };
  const done = h('button.link', { onclick: close }, 'Готово');
  const bodyEl = h(`div.sb${flush ? '.flush' : ''}`);
  api.bodyEl = bodyEl;
  box.append(h('div.sh', h('div.l', left === undefined ? null : left), h('h3', title), h('div.r', right === undefined ? done : right)), bodyEl);
  if (body) bodyEl.append(...[].concat(body));
  scrim.append(box);
  scrim.addEventListener('mousedown', (e) => { if (e.target === scrim) close(); });
  document.body.append(scrim); stack.push(api); syncSheetVisibility();
  return api;
}
export const closeTopSheet = () => { const t = stack[stack.length - 1]; if (t) { t.close(); return true; } return false; };
export const hasSheet = () => stack.length > 0;

// ---------- контекстное меню ----------
let activeMenu = null;
export function closeMenu() { if (activeMenu) { activeMenu.scrim.remove(); activeMenu.el.remove(); activeMenu.subs?.forEach((s) => s.remove()); activeMenu = null; document.body.classList.remove('context-menu-open'); } }
export function popMenu(anchor, items) {
  closeMenu();
  const scrim = h('div.menu-scrim', { oncontextmenu: (e) => { e.preventDefault(); closeMenu(); } });
  scrim.addEventListener('mousedown', closeMenu);
  const subs = [];
  const build = (list) => {
    const el = h('div.menu');
    for (const it of list) {
      if (!it) continue;
      if (it.divider) { el.append(h('div.mdiv')); continue; }
      const b = h('button.mi' + (it.danger ? '.danger' : ''), { disabled: it.disabled }, it.icon ? icon(it.icon, 17) : null, h('span', it.label), it.checked ? icon('check', 16, 'tick') : null, it.sub ? icon('chev-r', 15, 'chev') : null);
      if (it.sub) {
        let subEl = null;
        b.addEventListener('mouseenter', () => { subs.forEach((s) => s.remove()); subs.length = 0; subEl = build(it.sub); document.body.append(subEl); subs.push(subEl); b.classList.add('open'); const r = b.getBoundingClientRect(); place(subEl, r.right + 4, r.top, r.left - 4); });
        b.addEventListener('click', (e) => e.stopPropagation());
      } else {
        b.addEventListener('mouseenter', () => { subs.forEach((s) => s.remove()); subs.length = 0; });
        b.addEventListener('click', () => { closeMenu(); setTimeout(() => it.onClick?.(), 0); });
      }
      el.append(b);
    }
    return el;
  };
  const place = (el, x, y, altX) => {
    const r = el.getBoundingClientRect();
    if (x + r.width > innerWidth - 8) x = altX != null ? altX - r.width : innerWidth - r.width - 8;
    if (y + r.height > innerHeight - 8) y = Math.max(8, innerHeight - r.height - 8);
    el.style.left = Math.max(8, x) + 'px'; el.style.top = Math.max(8, y) + 'px';
  };
  const el = build(items); document.body.append(scrim, el);
  if (anchor instanceof Element) { const r = anchor.getBoundingClientRect(); place(el, r.right - el.offsetWidth, r.bottom + 6); }
  else place(el, anchor.x, anchor.y);
  activeMenu = { scrim, el, subs };
  document.body.classList.add('context-menu-open');
}

// ---------- тосты ----------
let toastRoot = null;
export function toast(message, { error = false, title } = {}) {
  toastRoot ||= document.body.appendChild(h('div.toasts'));
  const warn = error && /(?:^|\s)(?:не |нет |ошиб|недоступ|невозможно|отклон|пуст)/i.test(message) ? false : false;
  const t = h('div.toast' + (error ? '.err' : ''), h('div.ti', icon(error ? 'warn' : 'check-circle', 20)),
    h('div.tb', h('b', title || (error ? 'Не удалось выполнить действие' : 'Готово')), h('span', message)),
    h('button.tx', { onclick: () => dismiss() }, icon('x', 13)));
  const dismiss = () => { t.classList.add('out'); setTimeout(() => t.remove(), 260); };
  toastRoot.append(t); setTimeout(dismiss, error ? 6500 : 4200);
}

// ---------- диалоги ----------
export function confirmDialog({ title, message, ok = 'ОК', danger = false }) {
  return new Promise((res) => {
    let done = false; const fin = (v) => { if (!done) { done = true; s.close(); res(v); } };
    const s = sheet({ title, size: 'sm', left: null, right: null, onClose: () => { if (!done) { done = true; res(false); } },
      body: [message ? h('div.muted', { style: { lineHeight: 1.5 } }, message) : null,
        h('div', { style: { display: 'flex', gap: '10px', justifyContent: 'flex-end' } }, h('button.btn.sm', { onclick: () => fin(false) }, 'Отмена'),
          h('button.btn.sm' + (danger ? '.danger' : '.grad'), { onclick: () => fin(true) }, ok))] });
  });
}
export function promptDialog({ title, message, value = '', placeholder = '', ok = 'Сохранить' }) {
  return new Promise((res) => {
    let done = false; const fin = (v) => { if (!done) { done = true; s.close(); res(v); } };
    const input = h('input.field', { value, placeholder, onkeydown: (e) => { if (e.key === 'Enter') fin(input.value); } });
    const s = sheet({ title, size: 'sm', left: null, right: null, onClose: () => { if (!done) { done = true; res(null); } },
      body: [message ? h('div.muted', message) : null, input,
        h('div', { style: { display: 'flex', gap: '10px', justifyContent: 'flex-end' } }, h('button.btn.sm', { onclick: () => fin(null) }, 'Отмена'), h('button.btn.sm.grad', { onclick: () => fin(input.value) }, ok))] });
    setTimeout(() => { input.focus(); input.select(); }, 30);
  });
}

// ---------- индикатор занятости ----------
let busyEl = null;
export function showBusy(b) {
  if (!b) { busyEl?.remove(); busyEl = null; return; }
  if (!busyEl) { busyEl = h('div.busy', h('div.card')); document.body.append(busyEl); }
  const c = $('.card', busyEl);
  c.replaceChildren(b.fraction == null ? h('div.spin', { style: { width: '26px', height: '26px' } }) : h('div.pbar', h('i', { style: { width: Math.round(b.fraction * 100) + '%' } })), h('div', { style: { fontWeight: 600 } }, b.title));
}

export const toggle = (on, onChange) => { const t = h('button.toggle' + (on ? '.on' : ''), { role: 'switch', onclick: () => { on = !on; t.classList.toggle('on', on); onChange(on); } }); return t; };
