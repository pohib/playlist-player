// Экраны: библиотека и плейлист
import { h, formatTime, formatDuration, trackWord } from './util.js';
import { icon } from './icons.js';
import { popMenu, toast, confirmDialog } from './ui-core.js';
import { playlistCover, trackRow, trackCover } from './components.js';
import { prefs } from './prefs.js';
import { FAVORITES_ID, isPlayable, isOfflineTrack, downloadable, playable, totalSeconds, sourceLabel, favoriteKey, identityKey } from './store.js';
import { importLinkSheet, yandexAccountSheet, spotifyAccountSheet, editPlaylistSheet, editTrackSheet, pickPlaylistSheet, managerSheet, linkTrackSheet } from './sheets.js';
import { VKURL, YandexURL } from './urls.js';

const api = () => window.api;
const errText = (e) => (e && e.message) || String(e);

// ---------- общие действия ----------
export function addMenuItems(ctx) {
  return [
    { label: 'Добавить по ссылке…', icon: 'link', onClick: () => importLinkSheet(ctx) },
    { label: 'Добавить аудиофайлы', icon: 'file-plus', onClick: () => addFiles(ctx) },
    { label: 'Добавить папку с музыкой…', icon: 'folder-plus', onClick: () => addFolders(ctx) },
    { label: 'Создать пустой плейлист', icon: 'plus-circle', onClick: async () => { const { promptDialog } = await import('./ui-core.js'); const n = await promptDialog({ title: 'Новый плейлист', placeholder: 'Название', ok: 'Создать' }); if (n != null) ctx.nav.open(ctx.lib.createLocal(n)); } },
    { divider: true },
    { label: 'Плейлисты из Яндекс Музыки…', icon: 'music-list', onClick: async () => { const r = await api().ym.status(); r.ok && r.v.connected ? yandexAccountSheet(ctx) : toast('Подключите Яндекс в настройках, чтобы увидеть свои плейлисты.', { error: true, title: 'Нужен вход' }); } },
    { label: 'Плейлисты из Spotify…', icon: 'music-list', onClick: async () => { const r = await api().sp.status(); r.ok && r.v.connected ? spotifyAccountSheet(ctx) : toast('Подключите Spotify в настройках: нужен Client ID и вход.', { error: true, title: 'Нужен вход' }); } },
  ];
}
export async function addFiles(ctx, toPlaylist = null) {
  const r = await api().pickFiles(); if (!r.ok || !r.v.length) return;
  const n = toPlaylist ? await ctx.lib.addLocalFiles(r.v, toPlaylist) : await ctx.lib.importLocalTracks(r.v);
  afterLocal(ctx, n, `Добавлено треков: ${n}`); if (!toPlaylist && n) ctx.nav.open(ctx.lib.singlesId());
}
export async function addFolders(ctx) {
  const r = await api().pickFolders(); if (!r.ok || !r.v.length) return;
  const res = await ctx.lib.importFolders(r.v); afterLocal(ctx, res.tracks, `Плейлистов: ${res.playlists} · треков: ${res.tracks}`);
}
function afterLocal(ctx, n, ok) { if (ctx.lib.lastLocalImportError) toast(ctx.lib.lastLocalImportError, { error: true, title: 'Часть файлов не импортирована' }); if (n) toast(ok, { title: 'Импорт завершён' }); else if (!ctx.lib.lastLocalImportError) toast('Подходящих аудиофайлов не найдено.', { error: true }); }

export async function syncAction(ctx, id, matchOrder = false) {
  ctx.lib.setBusy({ title: 'Обновляю плейлист…', fraction: null });
  try { const r = await ctx.lib.syncPlaylist(id, matchOrder); toast(r.added || r.removed ? `Добавлено: ${r.added} · удалено: ${r.removed}` : 'Новых треков нет.', { title: 'Плейлист обновлён' }); }
  catch (e) { toast(errText(e), { error: true }); } finally { ctx.lib.setBusy(null); }
}
export function playPlaylist(ctx, id, shuffle = false) {
  const p = ctx.lib.playlist(id); if (!p) return; const list = playable(p);
  if (!list.length) return toast('В плейлисте пока нет треков с источником звука.', { error: true });
  ctx.player.setShuffle(shuffle); ctx.player.play(list, shuffle ? Math.floor(Math.random() * list.length) : 0);
}
export function playlistMenu(ctx, p, anchor) {
  const src = !!(p.sourceURL || p.spotifyID); const fav = p.id === FAVORITES_ID;
  popMenu(anchor, [
    { label: 'Играть', icon: 'play', onClick: () => playPlaylist(ctx, p.id) },
    { label: 'Перемешать', icon: 'shuffle', onClick: () => playPlaylist(ctx, p.id, true) },
    { divider: true },
    !fav ? { label: 'Изменить', icon: 'pencil', onClick: () => editPlaylistSheet(ctx, p.id) } : null,
    !fav ? { label: p.isPinned ? 'Открепить' : 'Закрепить', icon: 'pin', onClick: () => ctx.lib.setPinned(p.id, !p.isPinned) } : null,
    { label: 'Дублировать', icon: 'copy', onClick: async () => { const id = await ctx.lib.duplicatePlaylist(p.id); if (id) toast('Копия создана.'); } },
    src ? { label: 'Обновить из источника', icon: 'refresh', onClick: () => syncAction(ctx, p.id) } : null,
    !fav ? { divider: true } : null,
    !fav ? { label: 'Удалить', icon: 'trash', danger: true, onClick: async () => { if (await confirmDialog({ title: `Удалить «${p.title}»?`, message: 'Плейлист и скачанные в него файлы будут удалены. Исходные локальные файлы не затрагиваются.', ok: 'Удалить', danger: true })) { await ctx.lib.deletePlaylist(p.id); if (ctx.nav.route.id === p.id) ctx.nav.home(); } } } : null,
  ]);
}

function emptyState(ctx) {
  return h('div.empty', h('div.art', h('div', icon('music', 54))),
    h('div', h('h2', 'Ваша музыка — здесь'), h('p', 'Добавьте публичный плейлист VK или Яндекс Музыки по ссылке либо соберите библиотеку из аудиофайлов на компьютере.')),
    h('div.actions', h('button.btn.grad.block', { onclick: () => importLinkSheet(ctx) }, icon('link', 18), 'Добавить по ссылке'),
      h('button.btn.block', { onclick: () => addFolders(ctx) }, icon('folder-plus', 18), 'Выбрать папку с музыкой'),
      h('button.btn.block', { onclick: () => addFiles(ctx) }, icon('file-plus', 18), 'Выбрать аудиофайлы')),
    h('div.tiny.muted', 'Можно просто перетащить файлы или папки в окно · ', h('span.kbd', 'Ctrl+L'), ' — вставить ссылку'));
}

// ======================= библиотека =======================
function pcard(ctx, p) {
  const sub = [`${p.tracks.length} ${trackWord(p.tracks.length)}`, sourceLabel(p)].filter(Boolean).join(' · ');
  const dl = ctx.dl.job(p.id); const stat = ctx.dl.stats(p.id);
  const card = h('div.pcard', { draggable: p.id !== FAVORITES_ID ? 'true' : null, tabindex: 0, role: 'button', 'data-id': p.id, onclick: () => ctx.nav.open(p.id), oncontextmenu: (e) => { e.preventDefault(); playlistMenu(ctx, p, { x: e.clientX, y: e.clientY }); },
    onkeydown: (e) => { if (e.key === 'Enter') ctx.nav.open(p.id); } },
    h('div.pcover-wrap', h('div.pcover', playlistCover(p)),
      p.id === FAVORITES_ID ? h('div.badge', icon('heart-fill', 14)) : p.isPinned ? h('div.pin', icon('pin-fill', 13)) : null,
      dl ? h('div.badge', h('div.spin')) : (stat.total > 0 && stat.saved === stat.total && !dl) ? h('div.badge', { title: 'Скачано' }, icon('check', 14)) : null,
      h('button.play-fab', { title: 'Играть', onclick: (e) => { e.stopPropagation(); playPlaylist(ctx, p.id); } }, icon('play', 20))),
    h('div', h('div.pt', p.title), h('div.ps', sub)));
  if (p.id !== FAVORITES_ID) {
    card.addEventListener('dragstart', (e) => { e.dataTransfer.setData('text/pl', p.id); e.dataTransfer.effectAllowed = 'move'; card.classList.add('dragging'); });
    card.addEventListener('dragend', () => card.classList.remove('dragging'));
    card.addEventListener('dragover', (e) => { if (e.dataTransfer.types.includes('text/pl')) { e.preventDefault(); card.classList.add('dragover'); } });
    card.addEventListener('dragleave', () => card.classList.remove('dragover'));
    card.addEventListener('drop', (e) => { const id = e.dataTransfer.getData('text/pl'); card.classList.remove('dragover'); if (id) { e.preventDefault(); ctx.lib.dropPlaylist(id, p.id); } });
  }
  return card;
}
export function renderHome(ctx, root) {
  const q = ctx.query.trim(); const inner = h('div.content-inner'); root.replaceChildren(inner);
  if (q) {
    const hits = ctx.lib.search(q);
    inner.append(h('div.section-title', hits.length ? `Найдено: ${hits.length}${hits.length >= 120 ? '+' : ''}` : 'Ничего не найдено'));
    const list = h('div.tracks');
    for (const hit of hits) {
      const t = hit.track;
      list.append(trackRow(t, { ...rowOpts(ctx, hit.playlistId, ctx.lib.playlist(hit.playlistId)?.tracks || [t], { spectrum: false }), subtitle: hit.playlistTitle }), h('div.srch-sub', `в плейлисте «${hit.playlistTitle}»`));
    }
    inner.append(list); return;
  }
  const lists = ctx.lib.ordered;
  if (!lists.length) { inner.append(emptyState(ctx)); return; }
  if (prefs.get('app.listening.stats.enabled')) inner.append(h('div.metrics', h('div.metric', h('div.l', icon('clock', 12), 'ВРЕМЯ · 7 ДНЕЙ'), h('div.v', ctx.player.weeklyListeningSeconds > 0 ? formatDuration(ctx.player.weeklyListeningSeconds) : '0 мин')),
    h('div.metric', h('div.l', icon('play', 12), 'ЗАПУСКИ · 7 ДНЕЙ'), h('div.v', `${ctx.player.weeklyTrackCount} ${trackWord(ctx.player.weeklyTrackCount)}`))));
  if (prefs.get('app.listening.recent.enabled') && ctx.player.recentlyPlayed.length) {
    inner.append(h('div.section-title', 'Недавно прослушанное'), h('div.recent', ctx.player.recentlyPlayed.map((t) => h('button.rtile', { onclick: () => ctx.player.play([t], 0) }, trackCover(t, 78, 13), h('div.recent-meta', h('div.t', t.title), h('div.a', t.artist))))));
  }
  inner.append(h('div.section-title', 'Плейлисты'), h('div.grid', lists.map((p) => pcard(ctx, p))));
}

// ======================= трек: меню и опции =======================
export function rowOpts(ctx, pid, queueList, extra = {}) {
  const p = ctx.player;
  return { player: p, lib: ctx.lib, playlistId: pid, spectrum: prefs.get('app.spectrum.playlist.enabled'),
    onPlay: (t) => { const list = queueList.filter(isPlayable); const i = list.findIndex((x) => x.id === t.id); if (i < 0) return toast('У трека нет источника звука. Привяжите файл или ссылку VK через меню «⋯».', { error: true }); p.play(list, i); },
    onMenu: (e, t, anchor) => trackMenu(ctx, t, pid, anchor || { x: e.clientX, y: e.clientY }), ...extra };
}
export function trackMenu(ctx, t, pid, anchor) {
  const pl = ctx.lib.playlist(pid); const fav = ctx.lib.isFavorite(t); const ok = isPlayable(t);
  const ext = t.ymURL || t.spotifyURL || (t.vkAudioId ? `https://vk.ru/audio${t.vkAudioId.split('_').slice(0, 3).join('_')}` : null);
  popMenu(anchor, [
    ok ? { label: 'Играть следующим', icon: 'list-plus', onClick: () => { ctx.player.playNext(t); toast('Добавлено следующим в очередь.'); } } : null,
    ok ? { label: 'В конец очереди', icon: 'list-end', onClick: () => { ctx.player.enqueue(t); toast('Добавлено в очередь.'); } } : null,
    { label: fav ? 'Убрать из избранного' : 'В избранное', icon: fav ? 'heart-fill' : 'heart', onClick: () => ctx.lib.toggleFavorite(t) },
    { divider: true },
    { label: 'Скопировать в плейлист', icon: 'copy', onClick: () => pickPlaylistSheet(ctx, { title: 'Скопировать в…', exclude: pid, onPick: async (to) => { const n = await ctx.lib.transferTracks([t.id], pid, to, false); toast(n ? 'Трек скопирован.' : 'Этот трек уже есть в плейлисте.'); } }) },
    pid !== FAVORITES_ID || true ? { label: 'Переместить в плейлист', icon: 'arrow-up', onClick: () => pickPlaylistSheet(ctx, { title: 'Переместить в…', exclude: pid, onPick: async (to) => { await ctx.lib.transferTracks([t.id], pid, to, true); toast('Трек перемещён.'); } }) } : null,
    { divider: true },
    { label: 'Изменить название', icon: 'pencil', onClick: () => editTrackSheet(ctx, t, pid) },
    { label: ok ? 'Заменить / привязать звук' : 'Привязать звук', icon: 'link-plus', onClick: () => linkTrackSheet(ctx, pid, t) },
    !isOfflineTrack(t) && downloadable(pl).some((item) => item.id === t.id)
      ? { label: 'Скачать', icon: 'download', onClick: () => { ctx.dl.startTrack(pid, t.id); toast(`Начата загрузка: «${t.title}».`); } } : null,
    isOfflineTrack(t) ? { label: 'Удалить загрузку', icon: 'trash', onClick: async () => { await ctx.lib.removeDownload(t.id, pid); toast('Файл удалён с компьютера.'); } } : null,
    ext ? { label: 'Открыть в источнике', icon: 'ext', onClick: () => api().openExternal(ext) } : null,
    { divider: true },
    { label: 'Удалить из плейлиста', icon: 'trash', danger: true, onClick: () => ctx.lib.deleteTracks([t.id], pid) },
  ]);
}

// ======================= плейлист =======================
export function renderPlaylist(ctx, root) {
  const p = ctx.lib.playlist(ctx.nav.route.id);
  if (!p) { ctx.nav.home(); return; }
  const st = ctx.pl; const q = ctx.query.trim().toLowerCase();
  const inner = h('div.content-inner'); root.replaceChildren(inner);
  const list = playable(p); const missing = p.tracks.filter((t) => !isPlayable(t));
  const mins = totalSeconds(p);
  const meta = [`${p.tracks.length} ${trackWord(p.tracks.length)}`, mins ? formatDuration(mins) : null, sourceLabel(p)].filter(Boolean).join(' · ');
  const sync = p.lastSyncedAt ? `Обновлён ${new Date(p.lastSyncedAt).toLocaleString('ru-RU', { day: 'numeric', month: 'long', hour: '2-digit', minute: '2-digit' })}` : null;
  inner.append(h('div.pl-head', h('div.pcover', playlistCover(p)),
    h('div.meta', h('div.tiny.muted', { style: { fontWeight: 700, letterSpacing: '.8px' } }, p.id === FAVORITES_ID ? 'ИЗБРАННОЕ' : p.spotifyID ? 'ПЛЕЙЛИСТ SPOTIFY' : p.sourceURL ? 'ИМПОРТИРОВАННЫЙ ПЛЕЙЛИСТ' : 'ПЛЕЙЛИСТ'),
      h('h1', p.title), h('div.muted', meta), sync ? h('div.tiny.muted', sync) : null,
      h('div.row', h('button.btn.grad', { disabled: !list.length, onclick: () => playPlaylist(ctx, p.id) }, icon('play', 18), 'Играть'),
        h('button.btn', { disabled: !list.length, onclick: () => playPlaylist(ctx, p.id, true) }, icon('shuffle', 18), 'Перемешать')))));

  if (missing.length && p.id !== FAVORITES_ID) {
    inner.append(h('div.glasscard.missing-card', h('div.t', icon('warn', 18), `${missing.length} ${trackWord(missing.length)} без источника звука`),
      h('div.tiny.muted', 'Треки Яндекс Музыки и Spotify можно «оживить»: подобрать из других плейлистов, из папки с музыкой либо привязать вручную.'),
      h('div.row', h('button.btn.sm', { onclick: () => { const n = ctx.lib.autoMatchFromLibrary(p.id); toast(n ? `Подобрано треков: ${n}` : 'В других плейлистах ничего подходящего не нашлось.', { error: !n }); } }, icon('wand', 15), 'Подобрать из библиотеки'),
        h('button.btn.sm', { onclick: async () => { const r = await api().pickFolders(); if (!r.ok || !r.v.length) return; const res = await ctx.lib.matchFolder(r.v, p.id); toast(`Сопоставлено ${res.matched} из ${res.total}.`, { error: !res.matched }); } }, icon('folder', 15), 'Выбрать папку с музыкой…'))));
  }
  const dlp = downloadPanel(ctx, p); if (dlp) inner.append(dlp);

  // дорожки
  let tracks = p.tracks; if (q) tracks = tracks.filter((t) => t.title.toLowerCase().includes(q) || t.artist.toLowerCase().includes(q));
  if (!p.tracks.length) { inner.append(h('div.empty', { style: { marginTop: '20px' } }, h('p', 'В плейлисте пока нет треков.'),
    h('div.actions', h('button.btn.block', { onclick: () => addFiles(ctx, p.id) }, icon('file-plus', 18), 'Добавить аудиофайлы'), h('button.btn.block', { onclick: () => importLinkSheet(ctx, { forPlaylist: p.id }) }, icon('link', 18), 'Добавить трек по ссылке')))); return; }
  if (!tracks.length) { inner.append(h('div.center-col.muted', 'Ничего не найдено')); return; }
  const editing = st.edit && !q;
  const rows = h('div.tracks');
  const edit = editing ? { drag: { drop: (from, to) => { const a = p.tracks.findIndex((t) => t.id === from), b = p.tracks.findIndex((t) => t.id === to); if (a >= 0 && b >= 0 && a !== b) ctx.lib.moveTrack(p.id, a, b); } } } : null;
  for (const t of tracks) {
    const o = rowOpts(ctx, p.id, p.tracks, editing ? { edit: { ...edit, selected: st.sel.has(t.id), onToggle: (id) => { st.sel.has(id) ? st.sel.delete(id) : st.sel.add(id); ctx.refresh(); } } } : {});
    rows.append(trackRow(t, o));
  }
  inner.append(rows);
}

function downloadPanel(ctx, p) {
  const dl = ctx.dl; const s = dl.stats(p.id); if (!s.total) return null; const job = dl.job(p.id);
  const done = job ? job.done : s.saved, total = job ? job.total : s.total; const pct = total ? Math.round((done / total) * 100) : 0;
  const el = h('div.dlpanel', h('div.hd', h('div.ico', icon('download', 22)), h('div', h('div.tt', 'Офлайн-режим'), h('div.tiny.muted', job ? `Скачиваю ${job.done + 1} из ${job.total}…` : s.saved ? `Скачано ${s.saved} из ${s.total}` : 'Сохрани треки на компьютер')), h('div.pct', job ? `${pct}%` : `${s.saved}/${s.total}`)),
    h('div.bar', h('i', { style: { width: pct + '%' } })));
  if (job) {
    el.append(h('div.job', h('div.spin'), h('div', { style: { minWidth: 0 } }, h('div', { style: { fontWeight: 600, fontSize: '13px', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' } }, job.current?.title || '…'), h('div.tiny.muted', job.current?.artist || '')),
      h('button.x', { title: 'Отменить', onclick: () => dl.cancel(p.id) }, icon('x', 14))));
  } else {
    const rest = s.total - s.saved;
    el.append(h('div.acts', rest ? h('button.btn.dashed', { onclick: () => dl.start(p.id) }, icon('download', 17), s.saved ? `Докачать (${rest})` : 'Скачать плейлист') : h('div.btn.dashed.dl-complete', { style: { flex: 1, cursor: 'default' } }, icon('check-circle', 17), 'Всё скачано'),
      s.offline ? h('button.trash', { title: 'Удалить скачанное', onclick: async () => { if (await confirmDialog({ title: 'Удалить скачанные файлы?', message: 'Треки останутся в плейлисте и будут играть онлайн.', ok: 'Удалить', danger: true })) { const n = await ctx.lib.removeDownloads(p.id); toast(`Удалено файлов: ${n}`); } } }, icon('trash', 18)) : null));
    const failures = dl.lastResult?.pid === p.id ? (dl.lastResult.failures || []) : [];
    if (failures.length) {
      el.append(h('div.dl-failures',
        h('div.dl-failures-head',
          h('div.dl-failures-title', icon('alert-circle', 17), h('span', `Не удалось скачать · ${failures.length}`)),
          h('button.btn.sm.dl-retry', { onclick: () => dl.start(p.id, failures.map((item) => item.trackId)) }, icon('refresh-cw', 14), 'Повторить')
        ),
        h('div.dl-failure-list', ...failures.map((item) => h('div.dl-failure',
          h('div.dl-failure-icon', icon('music', 15)),
          h('div.dl-failure-meta',
            h('div.dl-failure-name', item.title),
            h('div.dl-failure-artist', item.artist),
            h('div.dl-failure-reason', item.error)
          )
        )))
      ));
    }
  }
  return el;
}

export function playlistToolsMenu(ctx, p, anchor) {
  const src = !!(p.sourceURL || p.spotifyID);
  popMenu(anchor, [
    { label: 'Добавить аудиофайлы', icon: 'file-plus', onClick: () => addFiles(ctx, p.id) },
    { label: 'Добавить трек по ссылке', icon: 'link', onClick: () => importLinkSheet(ctx, { forPlaylist: p.id }) },
    { divider: true },
    { label: 'Сортировка', icon: 'sort', sub: [ { label: 'По названию', onClick: () => ctx.lib.sortTracks(p.id, 'title') }, { label: 'По исполнителю', onClick: () => ctx.lib.sortTracks(p.id, 'artist') },
      { label: 'По длительности', onClick: () => ctx.lib.sortTracks(p.id, 'duration') }, { label: 'В обратном порядке', onClick: () => ctx.lib.sortTracks(p.id, 'reverse') } ] },
    p.id !== FAVORITES_ID ? { label: 'Изменить', icon: 'pencil', onClick: () => editPlaylistSheet(ctx, p.id) } : null,
    p.id !== FAVORITES_ID ? { label: p.isPinned ? 'Открепить' : 'Закрепить', icon: 'pin', onClick: () => ctx.lib.setPinned(p.id, !p.isPinned) } : null,
    { label: 'Дублировать', icon: 'copy', onClick: async () => { const id = await ctx.lib.duplicatePlaylist(p.id); if (id) { toast('Копия создана.'); ctx.nav.open(id); } } },
    src ? { divider: true } : null,
    src ? { label: 'Обновить из источника', icon: 'refresh', onClick: () => syncAction(ctx, p.id) } : null,
    src ? { label: 'Повторить порядок источника', icon: 'sort', onClick: () => syncAction(ctx, p.id, true) } : null,
    src ? { label: 'Удалять пропавшие при обновлении', icon: 'trash', checked: !!p.removeMissingOnSync, onClick: () => ctx.lib.setRemoveMissing(!p.removeMissingOnSync, p.id) } : null,
    p.id !== FAVORITES_ID ? { divider: true } : null,
    p.id !== FAVORITES_ID ? { label: 'Удалить плейлист', icon: 'trash', danger: true, onClick: async () => { if (await confirmDialog({ title: `Удалить «${p.title}»?`, message: 'Плейлист и скачанные в него файлы будут удалены. Исходные локальные файлы не затрагиваются.', ok: 'Удалить', danger: true })) { await ctx.lib.deletePlaylist(p.id); ctx.nav.home(); } } } : null,
  ]);
}

/** Плавающая панель режима правки. */
export function editBar(ctx, p) {
  const st = ctx.pl; const n = st.sel.size;
  const disabled = !n;
  const act = (ico, title, fn, danger) => h('button.eb' + (danger ? '.danger' : ''), { title, disabled, onclick: fn }, icon(ico, 17));
  return h('div.editbar', h('button.all', { onclick: () => { st.sel = st.sel.size === p.tracks.length ? new Set() : new Set(p.tracks.map((t) => t.id)); ctx.refresh(); } }, st.sel.size === p.tracks.length ? 'Снять всё' : 'Выбрать всё'),
    h('div.cnt', h('b', n), h('span', 'выбрано')),
    act('copy', 'Скопировать в плейлист', () => pickPlaylistSheet(ctx, { title: 'Скопировать в…', exclude: p.id, onPick: async (to) => { const c = await ctx.lib.transferTracks([...st.sel], p.id, to, false); toast(`Скопировано: ${c}`); st.sel = new Set(); ctx.refresh(); } })),
    act('arrow-up', 'Переместить в плейлист', () => pickPlaylistSheet(ctx, { title: 'Переместить в…', exclude: p.id, onPick: async (to) => { const c = await ctx.lib.transferTracks([...st.sel], p.id, to, true); toast(`Перемещено: ${c}`); st.sel = new Set(); ctx.refresh(); } })),
    act('trash', 'Удалить из плейлиста', async () => { if (await confirmDialog({ title: `Удалить ${n} ${trackWord(n)}?`, ok: 'Удалить', danger: true })) { await ctx.lib.deleteTracks([...st.sel], p.id); st.sel = new Set(); } }, true),
    h('button.eb', { title: 'Готово', onclick: () => { st.edit = false; st.sel = new Set(); ctx.refresh(); } }, icon('check', 18)));
}
