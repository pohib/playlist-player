// Корень приложения: навигация, верхняя панель, горячие клавиши, drag&drop
import { h, $, debounce } from './util.js';
import { icon } from './icons.js';
import { LibraryStore, FAVORITES_ID } from './store.js';
import { Player } from './player.js';
import { DownloadManager } from './downloads.js';
import { prefs, applyAccent } from './prefs.js';
import { initMedia } from './media.js';
import { bindSpectrum } from './components.js';
import { toast, popMenu, showBusy, closeTopSheet, closeMenu, hasSheet } from './ui-core.js';
import { renderHome, renderPlaylist, addMenuItems, playlistToolsMenu, editBar, syncAction, addFiles, addFolders } from './views.js';
import { createMini, openFullPlayer } from './player-ui.js';
import { settingsSheet, eqSheet, managerSheet, importLinkSheet } from './sheets.js';
import { recordAppTiming, registerAppPerformanceProbe } from './performance.js';

const lib = new LibraryStore(); const player = new Player(lib); const dl = new DownloadManager(lib);
const ctx = { lib, player, dl, query: '', pl: { edit: false, sel: new Set() }, full: null };
ctx.nav = { route: { name: 'home' },
  open(id) { ctx.query = ''; ctx.pl = { edit: false, sel: new Set() }; this.route = { name: 'playlist', id }; buildTop(); render(); $('.content')?.scrollTo(0, 0); },
  home() { ctx.query = ''; ctx.pl = { edit: false, sel: new Set() }; this.route = { name: 'home' }; buildTop(); render(); } };
ctx.openFull = () => { if (!ctx.full && player.currentTrack) openFullPlayer(ctx); };

let topEl, contentEl, searchInput, miniApi;
function mount() {
  const app = $('#app'); topEl = h('div.topbar'); contentEl = h('main.content'); app.replaceChildren(topEl, contentEl);
  miniApi = createMini(ctx); document.body.append(miniApi.el);
}

function buildTop() {
  const r = ctx.nav.route; const p = r.name === 'playlist' ? lib.playlist(r.id) : null;
  searchInput = h('input', { placeholder: p ? 'Поиск в плейлисте' : 'Поиск по библиотеке', value: ctx.query, spellcheck: 'false', oninput: (e) => { ctx.query = e.target.value; clr.classList.toggle('hidden', !ctx.query); debRender(); } });
  const clr = h('button.clear' + (ctx.query ? '' : '.hidden'), { onclick: () => { ctx.query = ''; searchInput.value = ''; clr.classList.add('hidden'); render(); searchInput.focus(); } }, icon('x', 15));
  const search = h('label.search', icon('search', 17), searchInput, clr);
  const btn = (ico, title, fn, cls = '') => h('button.ibtn' + (cls ? '.' + cls : ''), { title, onclick: fn }, icon(ico, 19));
  const acts = h('div.top-actions');
  if (p) {
    if (p.sourceURL || p.spotifyID) acts.append(btn('refresh', 'Обновить из источника', () => syncAction(ctx, p.id)));
    acts.append(btn('pencil', ctx.pl.edit ? 'Готово' : 'Режим правки', (e) => { ctx.pl.edit = !ctx.pl.edit; ctx.pl.sel = new Set(); buildTop(); render(); }, ctx.pl.edit ? 'accent' : ''),
      h('button.ibtn', { title: 'Ещё', onclick: (e) => playlistToolsMenu(ctx, p, e.currentTarget) }, icon('dots', 20)));
  } else acts.append(btn('list', 'Управление плейлистами', () => managerSheet(ctx)));
  acts.append(btn('eq', 'Эквалайзер (Ctrl+E)', () => eqSheet(ctx)), btn('gear', 'Настройки', () => settingsSheet(ctx)),
    h('button.ibtn.glass', { title: 'Добавить (Ctrl+L)', onclick: (e) => popMenu(e.currentTarget, addMenuItems(ctx)) }, icon('plus', 20)));
  // Windows caption buttons are provided by Electron's native titleBarOverlay.
  topEl.replaceChildren(...(p ? [h('button.ibtn', { title: 'Назад (Esc)', onclick: () => ctx.nav.home() }, icon('arrow-l', 21)), h('div.page-title', p.title)] : [h('div.page-title', 'Музыка')]), h('div.spacer'), search, acts);
}

let scroll = 0;
function render() {
  const startedAt = performance.now();
  try {
    const r = ctx.nav.route; scroll = contentEl.scrollTop;
    document.querySelectorAll('.editbar').forEach((e) => e.remove());
    if (r.name === 'playlist') {
      const p = lib.playlist(r.id); if (!p) return ctx.nav.home();
      renderPlaylist(ctx, contentEl);
      if (ctx.pl.edit) document.body.append(editBar(ctx, p));
      const t = $('.page-title', topEl); if (t && t.textContent !== p.title) t.textContent = p.title;
    } else renderHome(ctx, contentEl);
    contentEl.scrollTop = scroll;
  } finally { recordAppTiming('libraryRender', performance.now() - startedAt); }
}
registerAppPerformanceProbe('libraryRender', () => { const previous = contentEl.scrollTop; for (let i = 0; i < 3; i++) { render(); contentEl.scrollTop = previous; } });
registerAppPerformanceProbe('rowRefresh', () => refreshRows());
registerAppPerformanceProbe('miniPlayerUpdate', () => miniApi?.update());
registerAppPerformanceProbe('fullPlayerOpenClose', async () => { if (!player.currentTrack) return { available:false, reason:'no-active-track' }; if (ctx.full) return { available:true, skipped:'already-open' }; const started = performance.now(); ctx.openFull(); await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve))); const opened = !!ctx.full; if (opened) { ctx.full.close(); await new Promise((resolve) => setTimeout(resolve, 270)); } return { available:true, opened, elapsedMs:Number((performance.now() - started).toFixed(2)) }; });
const debRender = debounce(render, 120);
let pending = false; const refresh = () => { if (pending) return; pending = true; requestAnimationFrame(() => { pending = false; render(); }); };
ctx.refresh = () => { document.body.classList.toggle('noanim', !prefs.get('app.coverAnimation.enabled')); refresh(); miniApi?.update(); ctx.full ? null : null; };

/** Обновление подсветки играющего трека без полной перерисовки списка. */
function refreshRows() {
  for (const row of contentEl.querySelectorAll('.trow')) {
    if (!row._rebuild) continue; const id = row.dataset.id; const cur = player.currentTrack?.id === id; const st = `${cur}|${cur && player.isPlaying}`;
    if (row._state !== st) row.replaceWith(row._rebuild());
  }
}

// ---------- события ----------
lib.on('change', () => { if (ctx.nav.route.name === 'playlist' && !lib.playlist(ctx.nav.route.id)) return ctx.nav.home(); refresh(); });
lib.on('busy', showBusy);
let lastCur = null, lastPl = null;
player.on('state', () => { const k = player.currentTrack?.id, pl = player.isPlaying; if (k !== lastCur || pl !== lastPl) { lastCur = k; lastPl = pl; refreshRows(); } if (player.errorMessage && player.errorMessage !== ctx._lastErr) { ctx._lastErr = player.errorMessage; toast(player.errorMessage, { error: true, title: 'Не удалось воспроизвести' }); } });
player.on('summary', () => { if (ctx.nav.route.name === 'home' && (prefs.get('app.listening.stats.enabled') || prefs.get('app.listening.recent.enabled')) && !ctx.query) refresh(); });
dl.on('change', () => { if (ctx.nav.route.name === 'playlist' || ctx.nav.route.name === 'home') refresh(); });
dl.on('finish', (pid, job) => { const p = lib.playlist(pid); if (!p || job.cancelled) return; if (job.failed) toast(`Не скачано: ${job.failed}. ${job.lastError || ''}`, { error: true, title: `«${p.title}»` }); else toast(`Скачано треков: ${job.total}`, { title: `«${p.title}»` }); });
prefs.on('change', (k) => { if (k.startsWith('app.')) ctx.refresh(); });

// ---------- клавиатура ----------
const typing = () => { const e = document.activeElement; return e && (e.tagName === 'INPUT' || e.tagName === 'TEXTAREA' || e.isContentEditable); };
document.addEventListener('keydown', (e) => {
  const mod = e.ctrlKey || e.metaKey;
  if (e.key === 'Escape') { if (hasSheet()) return closeTopSheet(); closeMenu(); if (typing() && searchInput === document.activeElement && ctx.query) { ctx.query = ''; searchInput.value = ''; render(); return; } if (ctx.full) return ctx.full.close(); if (ctx.pl.edit) { ctx.pl.edit = false; buildTop(); render(); return; } if (ctx.nav.route.name === 'playlist') ctx.nav.home(); return; }
  if (mod && e.key.toLowerCase() === 'f') { e.preventDefault(); searchInput?.focus(); searchInput?.select(); return; }
  if (mod && e.key.toLowerCase() === 'l') { e.preventDefault(); importLinkSheet(ctx); return; }
  if (mod && e.key.toLowerCase() === 'e') { e.preventDefault(); eqSheet(ctx); return; }
  if (mod && e.key === ',') { e.preventDefault(); settingsSheet(ctx); return; }
  if (typing() || hasSheet()) return;
  if (e.code === 'Space') { e.preventDefault(); player.togglePlay(); }
  else if (e.key === 'ArrowRight') { e.preventDefault(); mod ? player.next() : player.seek(player.currentTime + 5); }
  else if (e.key === 'ArrowLeft') { e.preventDefault(); mod ? player.previous() : player.seek(player.currentTime - 5); }
  else if (e.key === 'ArrowUp') { e.preventDefault(); player.setVolume(player.volume + 0.05); }
  else if (e.key === 'ArrowDown') { e.preventDefault(); player.setVolume(player.volume - 0.05); }
  else if (e.key.toLowerCase() === 'm' && !mod) player.setVolume(player.volume > 0 ? 0 : 1);
});

// ---------- перетаскивание файлов в окно ----------
let dz = null, dragDepth = 0; const hasFiles = (e) => [...(e.dataTransfer?.types || [])].includes('Files');
document.addEventListener('dragenter', (e) => { if (!hasFiles(e)) return; dragDepth++; dz ||= document.body.appendChild(h('div.dropzone', 'Отпусти, чтобы добавить музыку')); });
document.addEventListener('dragleave', (e) => { if (!hasFiles(e)) return; if (--dragDepth <= 0) { dragDepth = 0; dz?.remove(); dz = null; } });
document.addEventListener('dragover', (e) => { if (hasFiles(e)) e.preventDefault(); });
document.addEventListener('drop', async (e) => {
  if (!hasFiles(e)) return; e.preventDefault(); dragDepth = 0; dz?.remove(); dz = null;
  const paths = [...e.dataTransfer.files].map((f) => window.api.pathForFile(f)).filter(Boolean); const files = [], dirs = [];
  for (const p of paths) { const r = await window.api.isDir(p); (r.ok && r.v ? dirs : files).push(p); }
  const r = ctx.nav.route; let n = 0, pc = 0;
  if (dirs.length) { const res = await lib.importFolders(dirs); n += res.tracks; pc += res.playlists; }
  if (files.length) { const to = r.name === 'playlist' ? r.id : null; const c = to ? await lib.addLocalFiles(files, to) : await lib.importLocalTracks(files); n += c; if (!to && c) ctx.nav.open(lib.singlesId()); }
  if (lib.lastLocalImportError) toast(lib.lastLocalImportError, { error: true, title: 'Часть файлов не импортирована' });
  if (n) toast(pc ? `Плейлистов: ${pc} · треков: ${n}` : `Добавлено треков: ${n}`, { title: 'Импорт завершён' }); else if (!lib.lastLocalImportError) toast('Подходящих аудиофайлов не найдено.', { error: true });
});
document.addEventListener('contextmenu', (e) => { if (!e.target.closest('input,textarea')) e.preventDefault(); });

// ---------- старт ----------
(async function boot() {
  try {
    document.body.classList.add({ win32: 'win', darwin: 'mac' }[window.api?.platform] || 'linux');
    applyAccent();
    document.body.classList.toggle('noanim', !prefs.get('app.coverAnimation.enabled'));

    // Сначала показываем интерфейс. Загрузка медиасервера и библиотеки
    // не должна оставлять окно пустым при задержке IPC или файловой системы.
    bindSpectrum(player);
    mount();
    buildTop();
    render();
    window.__app = ctx;

    // Библиотека и локальный медиасервер запускаются независимо. Раньше lib.load()
    // ожидал initMedia(), который мог бесконечно ждать готовности HTTP-сервера.
    const mediaTask = initMedia().catch((error) => {
      console.error('[boot] media initialization failed:', error);
      toast('Не удалось подготовить локальный медиасервер. Интерфейс доступен, но локальные и онлайн-файлы могут не воспроизводиться.', { error: true, title: 'Проблема аудиоподсистемы' });
    });
    const libraryTask = (async () => {
      try {
        await lib.load();
        render();
        miniApi.update();
      } catch (error) {
        console.error('[boot] library initialization failed:', error);
        toast('Не удалось загрузить библиотеку. Проверьте доступ к папке данных приложения.', { error: true, title: 'Ошибка библиотеки' });
      }
    })();
    await Promise.allSettled([mediaTask, libraryTask]);
    window.__playlistBootReady?.();
  } catch (error) {
    console.error('[boot] fatal renderer initialization error:', error);
    window.__playlistBootFailed?.(error);
  }
})();
