// Шиты (модальные окна): добавление, настройки, эквалайзер, очередь, таймер сна и т.д.
import { h, formatTime, clamp, uuid, unwrap } from './util.js';
import { icon } from './icons.js';
import { sheet, toast, toggle, confirmDialog, promptDialog, popMenu } from './ui-core.js';
import { prefs, ACCENTS, APPEARANCES, ACCENT_VARIANTS } from './prefs.js';
import { EQ, qToOctaves, octavesToQ, unwrapPhaseRadians, analyzeBandInteraction, findResponseIssues, calculateHeadroom, spectrumLevelToDbfs, spectrumDbfsToY } from './eq.js';
import { playlistCover, trackCover, spectrumCanvas } from './components.js';
import { FAVORITES_ID, isPlayable } from './store.js';
import { getAppPerformanceSnapshot, startAppPerformanceCapture } from './performance.js';

const api = () => window.api;
const errText = (e) => (e && e.message) || String(e);

// Draw a shape-preserving cubic curve through uniformly sampled values.
// Control points are constrained to each segment's endpoint range so the
// visual interpolation cannot invent overshoots around narrow EQ peaks.
const curveYBuffers = new WeakMap();
const curveGeometryBuffers = new WeakMap();
function traceSmoothCurve(ctx, values, yAt, width) {
  if (!values?.length) return;
  const count = values.length;
  const stepX = width / Math.max(1, count - 1);
  // Cache the X/control-point geometry: only Y values change on live spectrum
  // frames, while width and sample count remain stable between resizes.
  let geometry = curveGeometryBuffers.get(ctx);
  if (!geometry || geometry.width !== width || geometry.count !== count) {
    const x1s = new Float32Array(Math.max(0, count - 1)), x2s = new Float32Array(Math.max(0, count - 1));
    const cp1xs = new Float32Array(Math.max(0, count - 1)), cp2xs = new Float32Array(Math.max(0, count - 1));
    for (let i = 0; i < count - 1; i++) {
      const x1 = i * stepX, x2 = (i + 1) * stepX;
      const cp1x = x1 + (i === 0 ? stepX / 6 : stepX / 3);
      const cp2x = x2 - (i === count - 2 ? stepX / 6 : stepX / 3);
      x1s[i] = x1; x2s[i] = x2; cp1xs[i] = cp1x; cp2xs[i] = cp2x;
    }
    geometry = { width, count, x1s, x2s, cp1xs, cp2xs };
    curveGeometryBuffers.set(ctx, geometry);
  }
  // Reuse a per-context scratch buffer: the spectrum redraws every animation
  // frame, so allocating a fresh typed array here creates avoidable GC churn.
  let ys = curveYBuffers.get(ctx);
  if (!ys || ys.length !== count) { ys = new Float32Array(count); curveYBuffers.set(ctx, ys); }
  for (let i = 0; i < count; i++) ys[i] = yAt(values[i], i);
  ctx.moveTo(0, ys[0]);
  if (count === 1) return;
  for (let i = 0; i < count - 1; i++) {
    const x1 = geometry.x1s[i], x2 = geometry.x2s[i];
    const y0 = ys[i === 0 ? 0 : i - 1], y1 = ys[i];
    const y2 = ys[i + 1], y3 = ys[i + 2 < count ? i + 2 : count - 1];
    const low = Math.min(y1, y2), high = Math.max(y1, y2);
    // Uniform sample spacing makes the original endpoint-aware control-point
    // distances constant; use direct offsets instead of repeated min/max work.
    const cp1x = geometry.cp1xs[i], cp2x = geometry.cp2xs[i];
    const cp1y = clamp(y1 + (y2 - y0) / 6, low, high);
    const cp2y = clamp(y2 - (y3 - y1) / 6, low, high);
    ctx.bezierCurveTo(cp1x, cp1y, cp2x, cp2y, x2, y2);
  }
}

// ======================= добавление по ссылке =======================
export function importLinkSheet(ctx, { forPlaylist = null } = {}) {
  const input = h('textarea.field', { placeholder: 'https://vk.ru/music/playlist/…  ·  https://music.yandex.ru/users/…/playlists/…', rows: 3 });
  const err = h('div.err');
  const go = async () => {
    const link = input.value.trim(); if (!link) return; err.textContent = ''; s.bodyEl.style.opacity = .6; s.bodyEl.style.pointerEvents = 'none';
    ctx.lib.setBusy({ title: 'Загружаю…', fraction: null });
    try {
      let id;
      if (forPlaylist) { const added = await ctx.lib.addTrackByLink(link, forPlaylist); id = forPlaylist; toast(added ? 'Трек добавлен в плейлист.' : 'Этот трек уже есть в плейлисте.'); }
      else { id = await ctx.lib.importLink(link); const p = ctx.lib.playlist(id); toast(`«${p?.title}» · ${p?.tracks.length} ${'треков'}`, { title: 'Добавлено' }); }
      s.close(); ctx.nav.open(id);
    } catch (e) { err.textContent = errText(e); s.bodyEl.style.opacity = 1; s.bodyEl.style.pointerEvents = ''; }
    finally { ctx.lib.setBusy(null); }
  };
  const s = sheet({ title: forPlaylist ? 'Добавить трек по ссылке' : 'Добавить по ссылке', right: h('button.link', { onclick: () => s.close() }, 'Отмена'), body: [
    input,
    h('div', { style: { display: 'flex', gap: '10px' } },
      h('button.btn.sm', { onclick: async () => { const r = await api().readClipboard(); if (r.ok) input.value = r.v.trim(); input.focus(); } }, icon('copy', 16), 'Вставить из буфера'),
      h('button.btn.grad.sm', { style: { marginLeft: 'auto' }, onclick: go }, icon('plus', 16), 'Добавить')),
    err,
    h('div.help', { style: { padding: 0 } }, forPlaylist ? 'Ссылка на отдельный трек VK или Яндекс Музыки.' : 'Поддерживаются публичные плейлисты и профили VK, плейлисты и отдельные треки Яндекс Музыки, короткие ссылки vk.cc. Приватные плейлисты Яндекса доступны после входа в настройках.')] });
  setTimeout(() => input.focus(), 40);
  input.addEventListener('keydown', (e) => { if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) go(); });
  api().readClipboard().then((r) => { if (r.ok && /vk\.|music\.yandex/i.test(r.v) && !input.value) input.value = r.v.trim(); });
}

// ======================= настройки =======================
export function settingsSheet(ctx) {
  const s = sheet({ title: 'Настройки', size: 'lg' });
  let ym = { connected: false }, sp = { connected: false, clientId: '', redirect: '' }, info = {}, loginState = null;
  let updateInfo = null, updateBusy = false, updateReady = false, updateProgress = null, updateError = '';
  const unsub = api().on('ym:code', (c) => { loginState = { ...c, waiting: true }; render(); });
  const unsubUpdate = api().on('app:update:progress', (progress) => { updateProgress = progress; render(); });
  const origClose = s.close; s.close = () => { unsub(); unsubUpdate(); origClose(); };
  const row = (ico, label, control, help) => h('div.rowi', icon(ico, 20), h('div.grow', h('div', label), help ? h('div.tiny.muted', help) : null), control);
  const onPref = (k) => (v) => { prefs.set(k, v); ctx.refresh(); };

  async function load() {
    const [a, b, c, u] = await Promise.all([api().ym.status(), api().sp.status(), api().appInfo(), api().updates.status()]);
    ym = a.ok ? a.v : ym; sp = b.ok ? b.v : sp; info = c.ok ? c.v : {};
    if (u.ok && u.v) { updateInfo = u.v.pendingUpdate || updateInfo; updateReady = Boolean(u.v.ready && updateInfo?.hasUpdate); }
    render();
  }
  function render() {
    const activeAppearance = prefs.get('app.appearanceTheme');
    const visibleAccents = ACCENT_VARIANTS[activeAppearance] || ACCENT_VARIANTS.classic;
    const swatches = h('div.swatches', Object.entries(visibleAccents).map(([k, t]) => h('button.sw' + (prefs.get('app.accentTheme') === k ? '.on' : ''), { onclick: () => { prefs.set('app.accentTheme', k); render(); } },
      h('i', { style: { background: `linear-gradient(135deg, rgb(${t.a}), rgb(${t.b}))` } }, prefs.get('app.accentTheme') === k ? icon('check', 20) : null), t.title)));
    const appearanceSwatches = h('div.appearance-swatches', Object.entries(APPEARANCES).map(([key, theme]) =>
      h('button.appearance-swatch' + (prefs.get('app.appearanceTheme') === key ? '.on' : ''), {
        onclick: () => { prefs.set('app.appearanceTheme', key); render(); }
      }, h('i', { style: { background: theme.swatch } },
        prefs.get('app.appearanceTheme') === key ? icon('check', 18) : null), h('span', theme.title))
    ));
    const rates = [0.75, 1, 1.25, 1.5, 2];
    const updateStatus = updateBusy ? (updateProgress?.total ? `Загрузка: ${Math.floor(updateProgress.downloaded / updateProgress.total * 100)}%` : 'Проверка / подготовка…')
      : updateError || (updateInfo ? (updateInfo.hasUpdate ? `Доступна версия ${updateInfo.latestVersion}` : 'Установлена последняя версия') : 'Проверяйте наличие новых версий вручную.');
    const updatePercent = updateProgress?.total ? Math.min(100, Math.floor(updateProgress.downloaded / updateProgress.total * 100)) : 0;
    const performanceSnapshot = getAppPerformanceSnapshot();
    const updateBlock = [
      row('refresh', 'Проверить обновления', h('button.btn.sm', { disabled: updateBusy, onclick: checkUpdates }, updateBusy ? 'Проверка…' : 'Проверить'), updateStatus),
      updateInfo?.hasUpdate ? h('div.rowi', h('div.grow', h('div', `Playlist Player ${updateInfo.latestVersion}`), h('div.tiny.muted', updateInfo.releaseNotes || 'Новая версия доступна для установки.')),
        h('button.btn.sm.grad', { disabled: updateBusy || updateReady, onclick: downloadUpdate }, updateReady ? 'Скачано' : updateBusy ? 'Загрузка…' : 'Скачать')) : null,
      updateBusy && updateProgress?.total ? h('div.update-progress', h('i', { style: { width: `${updatePercent}%` } })) : null,
      updateReady ? row('check-circle', 'Обновление готово', h('button.btn.sm.grad', { onclick: installUpdate }, 'Установить и перезапустить'), 'Приложение закроется, запустится установщик Windows и сохранит вашу библиотеку.') : null
    ].filter(Boolean);
    const yandexBlock = ym.connected
      ? [row('check-circle', 'Яндекс подключён', h('button.btn.sm.danger', { onclick: async () => { await api().ym.logout(); loginState = null; load(); toast('Аккаунт Яндекс отключён.'); } }, 'Выйти из Яндекса'))]
      : loginState?.waiting
        ? [h('div.codebox', h('div.tiny.muted', 'КОД ПОДТВЕРЖДЕНИЯ'), h('div.code', loginState.code),
            h('div', { style: { display: 'flex', gap: '8px', justifyContent: 'center', marginTop: '10px' } },
              h('button.btn.sm', { onclick: () => api().writeClipboard(loginState.code).then(() => toast('Код скопирован.')) }, icon('copy', 15), 'Копировать'),
              h('button.btn.sm.grad', { onclick: () => api().openExternal(loginState.url) }, icon('ext', 15), 'Открыть страницу Яндекса'),
              h('button.btn.sm', { onclick: () => api().ym.cancelLogin() }, 'Отмена'))),
          h('div.help', 'Введите этот код на странице Яндекса. Приложение автоматически завершит вход после подтверждения.')]
        : [row('log-in', 'Войти через Яндекс ID', h('button.btn.sm.grad', { onclick: startYandex }, 'Войти'), 'Нужен для воспроизведения треков и приватных плейлистов'),];
    const spBlock = [
      h('div.rowi', h('div.grow', h('div.tiny.muted', 'Client ID'), h('input.field', { value: sp.clientId || '', placeholder: 'Spotify Client ID', style: { marginTop: '6px' }, onchange: async (e) => { await api().sp.setClientId(e.target.value); load(); } }))),
      h('div.help', 'Client ID создаётся в Spotify Developer Dashboard. Добавьте в настройках приложения Redirect URI: ', h('span.kbd', { style: { userSelect: 'text' } }, sp.redirect || 'http://127.0.0.1:8888/callback'),
        ' ', h('button.link', { onclick: () => api().writeClipboard(sp.redirect).then(() => toast('Redirect URI скопирован.')) }, 'копировать')),
      sp.connected ? row('check-circle', 'Spotify подключён', h('button.btn.sm.danger', { onclick: async () => { await api().sp.logout(); load(); toast('Spotify отключён.'); } }, 'Отключить Spotify'))
        : row('log-in', 'Подключить Spotify', h('button.btn.sm.grad', { onclick: startSpotify }, 'Войти'), 'Откроется браузер для подтверждения'),
    ];
    s.setBody([
      h('div.group', h('div.gh', 'Оформление'), h('div.appearance-label', 'Стиль интерфейса'), appearanceSwatches, h('div.appearance-label', 'Цвет акцента'), swatches,
        row('eq', 'Анимация обложки', toggle(prefs.get('app.coverAnimation.enabled'), onPref('app.coverAnimation.enabled')), 'Мягкий блик и свечение у играющего трека'),
        row('wave', 'Спектр в списке треков', toggle(prefs.get('app.spectrum.playlist.enabled'), onPref('app.spectrum.playlist.enabled'))),
        row('wave', 'Спектр в мини-плеере', toggle(prefs.get('app.spectrum.mini.enabled'), onPref('app.spectrum.mini.enabled'))),
        row('wave', 'Спектр в полном плеере', toggle(prefs.get('app.spectrum.full.enabled'), onPref('app.spectrum.full.enabled'))),
        ),
      h('div.group', h('div.gh', 'ДИАПАЗОН ШКАЛЫ DBFS'),
        h('div.tiny.muted.dbfs-range-note', 'Диапазон шкалы dBFS для каждого спектра настраивается независимо.'),
        ...[
          ['app.spectrum.range.playlist', 'Список треков'],
          ['app.spectrum.range.mini', 'Мини-плеер'],
          ['app.spectrum.range.full', 'Полный плеер']
        ].map(([key, label]) => {
          const initial = Math.max(24, Math.min(192, Number(prefs.get(key)) || 96));
          const output = h('output', { style:{ minWidth:'92px', textAlign:'right', fontVariantNumeric:'tabular-nums', fontWeight:800 } }, `−${initial}…0 dBFS`);
          const slider = h('input', { type:'range', min:24, max:192, step:24, value:initial, 'aria-label':`Диапазон шкалы dBFS · ${label}`, style:{ width:'min(190px, 30vw)' }, oninput:(event) => {
            const next = Math.max(24, Math.min(192, Number(event.target.value) || 96));
            prefs.set(key, next); output.textContent = `−${next}…0 dBFS`;
          } });
          return row('sliders', label, h('div', { style:{ display:'flex', alignItems:'center', gap:'10px', minWidth:0 } }, slider, output));
        })),
      h('div.group', h('div.gh', 'Главный экран'),
        row('clock', 'Недавно прослушанное', toggle(prefs.get('app.listening.recent.enabled'), onPref('app.listening.recent.enabled')), 'Компактная лента последних треков в библиотеке.'),
        row('gauge', 'Время и запуски треков', toggle(prefs.get('app.listening.stats.enabled'), onPref('app.listening.stats.enabled')), 'Сводка времени прослушивания и запусков за 7 дней.')),
      h('div.group', h('div.gh', 'Воспроизведение'), h('div.rowi', icon('gauge', 20), h('div.grow', 'Скорость'), h('div.seg', rates.map((r) => h('button' + (ctx.player.playbackRate === r ? '.on' : ''), { onclick: () => { ctx.player.setRate(r); render(); } }, r === 1 ? '1×' : r + '×'))))),
      h('div.group', h('div.gh', 'Яндекс Музыка'), ...yandexBlock),
      h('div.group', h('div.gh', 'Spotify'), ...spBlock),
      h('div.group', h('div.gh', 'Производительность приложения'),
        row('activity', 'Собрать замер производительности', h('button.btn.sm.grad', { disabled:performanceSnapshot.active, onclick:() => {
          if (startAppPerformanceCapture(20000)) { s.close(); toast('Полная автодиагностика запущена на 20 секунд: приложение проверит библиотеку, EQ, изображения и прокрутку.'); }
        } }, performanceSnapshot.active ? 'Идёт замер…' : 'Полная автодиагностика · 20 с'), 'Настройки закроются; диагностика проверит библиотеку, мини-плеер, краткое открытие/закрытие полного плеера (если выбран трек), EQ, обложки, layout и прокрутку. Воспроизведение не переключается.'),
        performanceSnapshot.active ? h('div.help', 'Идёт проверка построения библиотеки, мини-плеера, полного плеера, DOM/layout, обложек, АЧХ/фазы EQ, 32768-point спектра и прокрутки. Воспроизведение не запускается и не переключается.') :
        performanceSnapshot.latest ? [
          row('copy', 'Результат диагностического замера', h('button.btn.sm', { type:'button', onclick:async () => { try { await api().writeClipboard(JSON.stringify({ application:'Playlist Player', ...performanceSnapshot.latest }, null, 2)); toast('Результат замера скопирован в JSON.'); } catch { toast('Не удалось скопировать результат замера.', { error:true }); } } }, icon('copy',14), 'Копировать JSON'), 'Полный отчёт со сводными показателями, памятью и профилем операций.'),
          row('gauge', 'Средняя частота кадров', h('strong', `${performanceSnapshot.latest.fps} FPS`), `P95 кадра: ${performanceSnapshot.latest.frameP95Ms} мс · максимум: ${performanceSnapshot.latest.frameMaxMs} мс`),
          row('activity', 'Просадки кадров', h('strong', `${performanceSnapshot.latest.framesOver20Ms} / ${performanceSnapshot.latest.framesOver50Ms}`), 'Количество кадров дольше 20 / 50 мс'),
          row('cpu', 'Длинные задачи UI', h('strong', String(performanceSnapshot.latest.longTaskCount)), `Суммарно: ${performanceSnapshot.latest.longTaskTotalMs} мс · максимум: ${performanceSnapshot.latest.longTaskMaxMs} мс`),
          row('mouse-pointer', 'Прокрутка', h('strong', String(performanceSnapshot.latest.scrollEvents)), `Событий · P95 интервала: ${performanceSnapshot.latest.scrollIntervalP95Ms} мс`),
          row('timer', 'Задержка главного потока', h('strong', `${performanceSnapshot.latest.timerDriftP95Ms} мс`), 'P95 отклонения таймера от расписания'),
          row('memory-stick', 'Память JavaScript', h('strong', performanceSnapshot.latest.memory ? `${performanceSnapshot.latest.memory.usedMB} МБ` : 'Недоступно'), performanceSnapshot.latest.memory ? `Лимит: ${performanceSnapshot.latest.memory.limitMB} МБ` : 'Chromium не предоставил heap statistics'),
          row('layers', 'DOM и ресурсы', h('strong', `${performanceSnapshot.latest.domNodes} узлов`), `${performanceSnapshot.latest.resourceCount} ресурсов · ${performanceSnapshot.latest.animationCount} активных анимаций`),
          performanceSnapshot.latest.domLayout ? row('layout', 'DOM / layout', h('strong', `${performanceSnapshot.latest.domLayout.durationMs} мс`), `${performanceSnapshot.latest.domLayout.visibleNodes} видимых из ${performanceSnapshot.latest.domLayout.nodes} узлов`) : null,
          performanceSnapshot.latest.eqResponse ? row('audio-waveform', 'Расчёт EQ DSP', h('strong', `${performanceSnapshot.latest.eqResponse.elapsedMs} мс`), `${performanceSnapshot.latest.eqResponse.iterations} прохода · ${performanceSnapshot.latest.eqResponse.bands} полос · ${performanceSnapshot.latest.eqResponse.points} точек АЧХ и фазы`) : null,
          ...Object.entries(performanceSnapshot.latest.operations).map(([name, value]) => row('clock', name === 'fullPlayerFirstPaint' ? 'Первое обновление полного плеера' : name, h('strong', `${value.avgMs} мс`), `P95: ${value.p95Ms} мс · максимум: ${value.maxMs} мс · замеров: ${value.count}`))
        ] : h('div.help', 'Полная автодиагностика длится около 20 секунд и сама проверяет библиотеку, строки, DOM/layout, обложки, расчёт АЧХ/фазы EQ и прокрутку. Вручную ничего делать не нужно.')),
      h('div.group', h('div.gh', 'О приложении'),
        row('music', `Playlist Player Desktop ${info.version || ''}`, null, info.platform),
        ...updateBlock,
        info.dataPath ? h('div.rowi', icon('folder', 20), h('div.grow', h('div', 'Папка данных'), h('div.tiny.muted', { style: { userSelect: 'text', wordBreak: 'break-all' } }, info.dataPath))) : null,
        h('div.help', 'Горячие клавиши: ', h('span.kbd', 'Пробел'), ' пауза · ', h('span.kbd', '← →'), ' перемотка · ', h('span.kbd', 'Ctrl+← →'), ' трек · ', h('span.kbd', '↑ ↓'), ' громкость · ', h('span.kbd', 'Ctrl+F'), ' поиск · ', h('span.kbd', 'Ctrl+L'), ' добавить по ссылке · ', h('span.kbd', 'Ctrl+E'), ' эквалайзер.')),
    ]);
  }
  async function checkUpdates() {
    updateBusy = true; updateError = ''; updateProgress = null; render();
    try {
      updateInfo = await unwrap(api().updates.check());
      updateReady = false;
      if (updateInfo.hasUpdate) toast(`Доступна версия ${updateInfo.latestVersion}.`);
      else toast('Установлена последняя версия Playlist Player.');
    } catch (error) { updateError = errText(error); toast(updateError, { error: true }); }
    finally { updateBusy = false; render(); }
  }
  async function downloadUpdate() {
    updateBusy = true; updateProgress = null; updateError = ''; render();
    try { await unwrap(api().updates.download()); updateReady = true; toast('Обновление скачано и проверено.'); }
    catch (error) { updateError = errText(error); toast(updateError, { error: true }); }
    finally { updateBusy = false; render(); }
  }
  async function installUpdate() {
    try { await unwrap(api().updates.install()); }
    catch (error) { updateError = errText(error); toast(updateError, { error: true }); render(); }
  }
  async function startYandex() {
    loginState = { waiting: true, code: '…', url: '' }; render();
    try { await unwrap(api().ym.login()); loginState = null; toast('Яндекс Музыка подключена.'); } catch (e) { loginState = null; toast(errText(e), { error: true }); }
    load();
  }
  async function startSpotify() {
    try { toast('Открываю браузер для входа в Spotify…', { title: 'Spotify' }); await unwrap(api().sp.login()); toast('Spotify подключён.'); } catch (e) { toast(errText(e), { error: true }); }
    load();
  }
  render(); load();
  return s;
}

// ======================= аккаунты =======================
export function yandexAccountSheet(ctx) {
  const s = sheet({ title: 'Плейлисты Яндекса', size: 'lg', right: null, left: h('button.link', { onclick: () => s.close() }, 'Закрыть') });
  s.setBody(h('div.center-col', h('div.spin'), h('div.muted', 'Загружаю список плейлистов…')));
  (async () => {
    let list; try { list = await unwrap(api().ym.accountPlaylists()); } catch (e) { s.setBody(h('div.err', errText(e))); return; }
    const sel = new Set(); const imported = (p) => ctx.lib.playlists.some((x) => x.sourceURL && x.sourceURL.includes(`/users/${p.id.split(':')[0]}/playlists/${p.id.split(':')[1]}`));
    const rows = list.map((p) => { const r = h('button.listrow', { onclick: () => { sel.has(p.id) ? sel.delete(p.id) : sel.add(p.id); r.classList.toggle('sel'); r.querySelector('.chk').replaceChildren(icon(sel.has(p.id) ? 'check-fill' : 'circle', 22)); upd(); } },
      h('span.chk', icon('circle', 22)), h('div.cover', { style: { width: '44px', height: '44px', borderRadius: '10px', background: 'rgba(255,255,255,.08)' } }, p.coverURL ? h('img', { src: p.coverURL }) : icon('music', 18)),
      h('div.grow', h('div.t', p.title), h('div.s', `${p.trackCount} ${'треков'}${imported(p) ? ' · уже в библиотеке' : ''}`))); return r; });
    const btn = h('button.btn.grad.block', { disabled: true, onclick: run }, 'Импортировать выбранные');
    const upd = () => { btn.disabled = !sel.size; btn.textContent = sel.size ? `Импортировать выбранные (${sel.size})` : 'Импортировать выбранные'; };
    async function run() {
      let ok = 0; const fails = [];
      for (const p of list.filter((x) => sel.has(x.id))) { ctx.lib.setBusy({ title: `Импорт: ${p.title}`, fraction: null }); try { await ctx.lib.importYandexPlaylist(p.url); ok++; } catch (e) { fails.push(`${p.title}: ${errText(e)}`); } }
      ctx.lib.setBusy(null); if (ok) toast(`Импортировано плейлистов: ${ok}`); if (fails.length) toast(fails.join('\n'), { error: true }); s.close();
    }
    s.setBody([h('div.vlist', { style: { padding: 0 } }, rows), btn]);
  })();
}
export function spotifyAccountSheet(ctx) {
  const s = sheet({ title: 'Плейлисты Spotify', size: 'lg', right: null, left: h('button.link', { onclick: () => s.close() }, 'Закрыть') });
  s.setBody(h('div.center-col', h('div.spin'), h('div.muted', 'Загружаю список плейлистов…')));
  (async () => {
    let list; try { list = await unwrap(api().sp.accountPlaylists()); } catch (e) { s.setBody(h('div.err', errText(e))); return; }
    const sel = new Set(); let saved = false;
    const btn = h('button.btn.grad.block', { disabled: true, onclick: run }, 'Импортировать выбранные');
    const upd = () => { const n = sel.size + (saved ? 1 : 0); btn.disabled = !n; btn.textContent = n ? `Импортировать выбранные (${n})` : 'Импортировать выбранные'; };
    const mk = (title, sub, cover, on) => { let on_ = false; const r = h('button.listrow', { onclick: () => { on_ = !on_; on(on_); r.classList.toggle('sel', on_); r.querySelector('.chk').replaceChildren(icon(on_ ? 'check-fill' : 'circle', 22)); upd(); } },
      h('span.chk', icon('circle', 22)), h('div.cover', { style: { width: '44px', height: '44px', borderRadius: '10px', background: 'rgba(255,255,255,.08)' } }, cover ? h('img', { src: cover }) : icon('music', 18)), h('div.grow', h('div.t', title), h('div.s', sub))); return r; };
    const rows = [mk('Медиатека Spotify', 'Сохранённые треки', null, (v) => { saved = v; }), ...list.map((p) => mk(p.title, `${p.trackCount} треков`, p.coverURL, (v) => (v ? sel.add(p.id) : sel.delete(p.id))))];
    async function run() {
      let ok = 0; const fails = [];
      if (saved) { ctx.lib.setBusy({ title: 'Импорт: Медиатека Spotify', fraction: null }); try { await ctx.lib.importSpotifySaved(); ok++; } catch (e) { fails.push(errText(e)); } }
      for (const p of list.filter((x) => sel.has(x.id))) { ctx.lib.setBusy({ title: `Импорт: ${p.title}`, fraction: null }); try { await ctx.lib.importSpotifyPlaylist(p); ok++; } catch (e) { fails.push(`${p.title}: ${errText(e)}`); } }
      ctx.lib.setBusy(null); if (ok) toast(`Импортировано плейлистов: ${ok}`); if (fails.length) toast(fails.join('\n'), { error: true }); s.close();
    }
    s.setBody([h('div.vlist', { style: { padding: 0 } }, rows), btn]);
  })();
}

// ======================= эквалайзер =======================
const fmtHz = (f) => (f >= 1000 ? (f / 1000).toFixed(f >= 10000 ? 0 : 1).replace('.0', '') + 'k' : Math.round(f) + '');
function vslider(value, onInput) {
  const el = h('div.vslider', h('div.tr'), h('div.zero')); const fl = h('div.fl'), kn = h('div.kn'); el.append(fl, kn);
  const set = (v) => { const y = (1 - (v + EQ.maxGain) / (2 * EQ.maxGain)) * 100; kn.style.top = y + '%'; const mid = 50; fl.style.top = Math.min(y, mid) + '%'; fl.style.height = Math.abs(y - mid) + '%'; };
  let dragRect = null, pendingY = null, frame = 0;
  const flush = () => {
    frame = 0;
    if (pendingY == null || !dragRect) return;
    const y = pendingY; pendingY = null;
    onInput(clamp((1 - (y - dragRect.top) / Math.max(1, dragRect.height)) * 2 * EQ.maxGain - EQ.maxGain, -EQ.maxGain, EQ.maxGain));
  };
  const schedule = (clientY) => { pendingY = clientY; if (!frame) frame = requestAnimationFrame(flush); };
  el.addEventListener('pointerdown', (event) => {
    if (event.button !== 0) return;
    dragRect = el.getBoundingClientRect(); el.setPointerCapture(event.pointerId);
    schedule(event.clientY);
    const move = (next) => schedule(next.clientY);
    const finish = (next) => {
      if (next?.clientY != null) pendingY = next.clientY;
      if (frame) cancelAnimationFrame(frame);
      flush(); dragRect = null;
      el.removeEventListener('pointermove', move); el.removeEventListener('pointerup', finish); el.removeEventListener('pointercancel', finish);
    };
    el.addEventListener('pointermove', move); el.addEventListener('pointerup', finish); el.addEventListener('pointercancel', finish);
  });
  el.addEventListener('dblclick', () => onInput(0)); el.set = set; set(value); return el;
}
export function eqSheet(ctx) {
  const eq = ctx.player.eq; const s = sheet({ title: 'Параметрический эквалайзер', size: 'lg' });
  s.el.classList.add('eq-pro-sheet');
  const off = new OfflineAudioContext(1, 1, 48000); const filters = Array.from({ length: EQ.maxBands }, () => Array.from({ length: 4 }, () => off.createBiquadFilter()));
  const graphPoints = 1024; const canvas = h('canvas.eqcurve', { tabindex: 0, title: 'Перетаскивайте точку и маркеры Q. Стрелки — частота/усиление, Shift + стрелки — Q; [ и ] выбирают полосу, Ctrl+C копирует её, Ctrl+V вставляет, B — bypass, S — solo, Home — сброс; правая кнопка мыши по точке — сброс полосы.' }); const spectrumOverlay = h('canvas.eq-spectrum-overlay', { 'aria-hidden':'true' }); const hoverOverlay = h('canvas.eq-hover-overlay', { 'aria-hidden':'true' }); const graphCanvasStack = h('div.eq-curve-stack', canvas, spectrumOverlay, hoverOverlay); const freqs = new Float32Array(graphPoints).map((_, i) => EQ.minF * Math.pow(EQ.maxF / EQ.minF, i / (graphPoints - 1))); const mag = new Float32Array(graphPoints), ph = new Float32Array(graphPoints); let showPhase = false;
  const phaseToggle = h('button.chip.eq-phase-toggle', { type:'button', 'aria-pressed':'false', onclick: () => { showPhase = !showPhase; phaseToggle.classList.toggle('on', showPhase); phaseToggle.setAttribute('aria-pressed', String(showPhase)); phaseToggle.textContent = showPhase ? 'Фаза: вкл' : 'Фаза: выкл'; drawGraph(); } }, 'Фаза: выкл');
  let spectrumMode = 'post';
  let graphRangeDb = 18;
  // One projection function keeps the summed response, band curves, markers and hover on the same dB viewport.
  const projectResponseY = (db, height, range = graphRangeDb) => height / 2 - (clamp(db, -range, range) / range) * (height / 2);
  const graphScaleButtons = [6, 12, 18, 24].map((range) => h('button.chip' + (range === graphRangeDb ? '.on' : ''), { type:'button', 'aria-pressed':String(range === graphRangeDb), title:`Вертикальный масштаб АЧХ ±${range} dB`, onclick: () => { if (graphRangeDb === range) return; graphRangeDb = range; lastDrawSignature = null; graphScaleButtons.forEach((button, index) => { const active = [6, 12, 18, 24][index] === graphRangeDb; button.classList.toggle('on', active); button.setAttribute('aria-pressed', String(active)); }); hoverOverlayDirty = true; drawGraph(); } }, `±${range}`));
  const graphScaleControl = h('div.eq-graph-scale', h('span.tiny.muted', 'Масштаб'), ...graphScaleButtons);
  let headroomRecommendation = eq.outputGain;
  const headroomStatus = h('strong', 'Рассчитываю запас по уровню…');
  const headroomDetails = h('span', 'Расчётный выходной пик: АЧХ + ручной Output Gain. Автоматическая компенсация отключена; рекомендация применяется только вручную. Не заменяет true-peak анализ исходного аудио.');
  const headroomApply = h('button.chip', { type:'button', disabled:true, onclick: () => { eq.setOutputGain(headroomRecommendation); updateSliders(); requestAnimationFrame(drawGraph); } }, 'Уменьшить Output Gain');
  const headroomPanel = h('div.eq-headroom', h('div.eq-headroom-copy', headroomStatus, headroomDetails), headroomApply);
  const inputMeterValue = h('strong', '−∞ dBFS');
  const outputMeterValue = h('strong', '−∞ dBFS');
  const inputMeterMeta = h('span', 'RMS −∞ · TP −∞ dBTP');
  const outputMeterMeta = h('span', 'RMS −∞ · TP −∞ dBTP');
  const inputMeterBar = h('i');
  const outputMeterBar = h('i');
  const levelMeterPanel = h('div.eq-level-meters',
    h('div.eq-level-meter', h('div.eq-level-heading', h('b', 'Вход · до EQ'), inputMeterValue),
      h('div.eq-level-track', inputMeterBar), inputMeterMeta),
    h('div.eq-level-meter', h('div.eq-level-heading', h('b', 'Выход · после EQ'), outputMeterValue),
      h('div.eq-level-track', outputMeterBar), outputMeterMeta));
  const spectrumSettings = ctx.player.spectrum?.configure?.() || { sensitivityDb:0, smoothing:0.72, peakFall:0.0035, rangeDb:96, resolution:8192 };
  let spectrumRangeDb = clamp(Number(spectrumSettings.rangeDb) || 96, 24, 192);
  const makeSpectrumSetting = (label, key, min, max, step, format) => {
    const value = h('output', format(spectrumSettings[key]));
    const control = h('input', { type:'range', min, max, step, value:spectrumSettings[key], oninput:(event) => {
      const next = Number(event.target.value);
      const settings = { [key]:next };
      const updated = ctx.player.spectrum?.configure?.(settings) || { ...spectrumSettings, ...settings };
      ctx.player.preEqSpectrum?.configure?.(settings);
      if (key === 'rangeDb') spectrumRangeDb = updated.rangeDb;
      value.textContent = format(updated[key]);
    } });
    return h('label.eq-spectrum-control' + (key === 'rangeDb' ? '.eq-spectrum-control-range' : ''), h('span', label), control, value);
  };
  const spectrumSettingsPanel = h('details.eq-spectrum-settings',
    h('summary', 'Настройки спектроанализатора'),
    h('div.eq-spectrum-settings-grid',
      makeSpectrumSetting('Чувствительность', 'sensitivityDb', -24, 24, 1, (v) => `${v > 0 ? '+' : ''}${Number(v).toFixed(0)} dB`),
      makeSpectrumSetting('Сглаживание', 'smoothing', 0.1, 0.95, 0.05, (v) => Number(v).toFixed(2)),
      makeSpectrumSetting('Спад пиков', 'peakFall', 0.001, 0.02, 0.001, (v) => Number(v).toFixed(3)),
      h('label.eq-spectrum-control', h('span', 'Разрешение FFT'), h('select', { value:String(spectrumSettings.resolution), onchange:(event) => {
        const settings = { resolution:Number(event.target.value) };
        const updated = ctx.player.spectrum?.configure?.(settings) || { ...spectrumSettings, ...settings };
        ctx.player.preEqSpectrum?.configure?.(settings);
        event.target.value = String(updated.resolution);
      } }, [2048,4096,8192,16384,32768].map((value) => h('option', { value:String(value) }, `${({2048:'Low',4096:'Medium',8192:'High',16384:'Very high',32768:'Maximum'})[value]} · ${value}`)))),
      makeSpectrumSetting('Диапазон шкалы dBFS', 'rangeDb', 24, 192, 24, (v) => `−${Number(v).toFixed(0)}…0 dBFS`)));
  const spectrumModeLabels = { post:'Спектр: после EQ', pre:'Спектр: до EQ', compare:'Спектр: сравнение' };
  const spectrumModeToggle = h('button.chip.eq-spectrum-mode', { type:'button', title:'Переключить спектр до EQ, после EQ или сравнение', 'aria-label':spectrumModeLabels[spectrumMode], onclick: () => { spectrumMode = ({ post:'pre', pre:'compare', compare:'post' })[spectrumMode]; spectrumModeToggle.textContent = spectrumModeLabels[spectrumMode]; spectrumModeToggle.setAttribute('aria-label', spectrumModeLabels[spectrumMode]); spectrumModeToggle.classList.toggle('on', spectrumMode === 'compare'); drawGraph(); } }, spectrumModeLabels[spectrumMode]);
  let graphCacheKey = null, lastDrawSignature = null;
  // The frequency/dB grid is independent of the live EQ response. Rasterize it
  // once per canvas size and vertical range, then composite it for each curve update.
  let graphGridCanvas = null, graphGridKey = null;
  const getGraphGrid = (width, height, d) => {
    const key = width + ':' + height + ':' + graphRangeDb;
    if (key === graphGridKey && graphGridCanvas) return graphGridCanvas;
    if (!graphGridCanvas) graphGridCanvas = document.createElement('canvas');
    graphGridCanvas.width = width; graphGridCanvas.height = height;
    const grid = graphGridCanvas.getContext('2d');
    grid.clearRect(0, 0, width, height);
    grid.font = `${10 * d}px Segoe UI, sans-serif`;
    grid.lineWidth = d;
    grid.strokeStyle = 'rgba(255,255,255,.105)';
    grid.fillStyle = 'rgba(255,255,255,.48)';
    grid.beginPath();
    for (const db of [-graphRangeDb, -graphRangeDb * 2 / 3, -graphRangeDb / 3, 0, graphRangeDb / 3, graphRangeDb * 2 / 3, graphRangeDb]) {
      const y = height / 2 - (db / graphRangeDb) * (height / 2);
      grid.moveTo(0, y); grid.lineTo(width, y);
      grid.fillText(`${Number(db.toFixed(1))} dB`, 7 * d, y - 3 * d);
    }
    const logRange = Math.log(EQ.maxF / EQ.minF);
    for (const f of [20, 50, 100, 200, 500, 1000, 2000, 5000, 10000, 20000]) {
      const x = Math.log(f / EQ.minF) / logRange * width;
      grid.moveTo(x, 0); grid.lineTo(x, height);
      const label = f >= 1000 ? `${f / 1000}k` : `${f}`;
      grid.textAlign = f === EQ.minF ? 'left' : f === EQ.maxF ? 'right' : 'center';
      grid.fillText(label, f === EQ.minF ? 5 * d : f === EQ.maxF ? width - 5 * d : x, height - (f === EQ.minF || f === EQ.maxF ? 17 : 5) * d);
      grid.textAlign = 'left';
    }
    grid.stroke();
    graphGridKey = key;
    return graphGridCanvas;
  };
  let graphGradient = null, graphGradientKey = '';
  // Per-band response paths are independent of the other filters. During a drag
  // only the edited band changes, so keep the remaining 1024-point paths intact.
  const bandCurvePaths = new Array(eq.gains.length);
  const drawCurve = () => {
    const r = canvas.getBoundingClientRect(), d = devicePixelRatio || 1; const width = Math.max(1, Math.round(r.width * d)), height = Math.max(1, Math.round(r.height * d)); if (canvas.width !== width || canvas.height !== height) { canvas.width = width; canvas.height = height; } const c = canvas.getContext('2d'), canvasWidth = canvas.width, H = canvas.height, W = canvasWidth;
    const cacheKey = JSON.stringify([eq.enabled, eq.soloBand, eq.outputGain, selectedBand, eq.freqs, eq.gains, eq.q, eq.types, eq.slopes, eq.bypassed]);
    const drawSignature = JSON.stringify([cacheKey, graphRangeDb, showPhase, width, height]);
    if (drawSignature === lastDrawSignature) return;
    hoverOverlayDirty = true;
    if (cacheKey !== graphCacheKey || !graphSnapshot) {
      const butterworthQ = { 12:[0.7071], 24:[0.5412,1.3065], 36:[0.5176,0.7071,1.9319], 48:[0.5098,0.6013,0.8999,2.5629] };
      filters.slice(0, eq.gains.length).forEach((chain, i) => chain.forEach((f, stage) => {
        const type = eq.types[i], slope = type === 'lowpass' || type === 'highpass', active = slope ? eq.slopes[i] / 12 : 1, solo = eq.soloBand === i;
        f.type = solo ? (stage === 0 ? 'bandpass' : 'peaking') : (stage < active ? type : 'peaking'); f.frequency.value = eq.freqs[i];
        f.Q.value = slope && !solo && stage < active ? butterworthQ[eq.slopes[i]][stage] : eq.q[i];
        f.gain.value = eq.enabled && !eq.bypassed[i] && (eq.soloBand == null || solo) && !slope && !solo && type !== 'bandpass' && stage === 0 ? eq.gains[i] : 0;
      }));
      const totalPhase = new Float32Array(graphPoints);
      const individual = filters.slice(0, eq.gains.length).map((chain, band) => {
        const response = new Float32Array(graphPoints).fill(1), active = eq.enabled && !eq.bypassed[band] && (eq.soloBand == null || eq.soloBand === band);
        chain.forEach((f) => {
          f.getFrequencyResponse(freqs, mag, ph);
          for (let i = 0; i < graphPoints; i++) { response[i] *= mag[i]; if (active) totalPhase[i] += ph[i]; }
        });
        if (['lowpass','highpass'].includes(eq.types[band])) {
          const gain = Math.pow(10, eq.gains[band] / 20);
          for (let i = 0; i < graphPoints; i++) response[i] *= gain;
        }
        return response;
      });
      const activeBands = eq.gains.map((_, band) => eq.enabled && !eq.bypassed[band] && (eq.soloBand == null || eq.soloBand === band));
      const interaction = analyzeBandInteraction(individual, activeBands, selectedBand);
      const headroom = calculateHeadroom(interaction.totalDb, eq.outputGain);
      headroomRecommendation = headroom.recommendedOutputGainDb;
      headroomStatus.textContent = `Пик АЧХ ${headroom.peakResponseDb >= 0 ? '+' : ''}${headroom.peakResponseDb.toFixed(1)} dB · Output Gain ${eq.outputGain >= 0 ? '+' : ''}${eq.outputGain.toFixed(1)} dB · расчётный выход ${headroom.outputPeakDb.toFixed(1)} dBFS`;
      headroomDetails.textContent = headroom.clippingRiskDb > 0.05 ? `Выходной уровень превышает целевой −1 dBFS на ${headroom.clippingRiskDb.toFixed(1)} dB. Рекомендуется уменьшить ручное усиление.` : `Запас относительно целевого −1 dBFS: ${headroom.headroomDb.toFixed(1)} dB. Оценка для входа 0 dBFS, не true-peak анализ.`;
      headroomApply.disabled = headroom.clippingRiskDb <= 0.05 || headroom.limited || Math.abs(headroomRecommendation-eq.outputGain)<0.24;
      headroomApply.textContent = headroomApply.disabled ? 'Запас по уровню достаточен' : `Установить Output Gain ${headroomRecommendation.toFixed(1)} dB`;
      const conflictSpans = [];
      let conflictStart = -1;
      for (let i = 0; i <= graphPoints; i++) {
        const conflict = i < graphPoints && interaction.boostDb[i] >= 3 && interaction.cutDb[i] >= 3 && interaction.cancellationDb[i] >= 3;
        if (conflict && conflictStart < 0) conflictStart = i;
        else if (!conflict && conflictStart >= 0) { conflictSpans.push([conflictStart, i - 1]); conflictStart = -1; }
      }
      graphSnapshot = { individualDb:interaction.bandDb, totalDb:interaction.totalDb, conflictSpans, activeBands, interaction, phase:unwrapPhaseRadians(totalPhase) };
      const issues = eq.enabled ? findResponseIssues(freqs, interaction.totalDb, { thresholdDb: 3, minOctaves: .4, maxIssues: 3 }) : [];
      const nextSignature = issues.map((item) => item.kind + ':' + item.index + ':' + item.levelDb.toFixed(1)).join('|') + '|' + activeBands.map((active, band) => active ? band + ':' + eq.freqs[band] + ':' + eq.gains[band] : '').join(',');
      if (nextSignature !== issueSignature) {
        issueSignature = nextSignature;
        const recommendations = issues.map((item) => {
          let target = -1, distance = Infinity;
          for (let band = 0; band < eq.gains.length; band++) {
            if (!activeBands[band] || ['lowpass','highpass'].includes(eq.types[band])) continue;
            const currentDistance = Math.abs(Math.log2(item.frequency / eq.freqs[band]));
            if (currentDistance < distance) { distance = currentDistance; target = band; }
          }
          if (target < 0 || distance > 2.5) return null;
          const correction = clamp(-item.levelDb * .5, -3, 3);
          if (Math.abs(correction) < .25) return null;
          const nextGain = clamp(eq.gains[target] + correction, -EQ.maxGain, EQ.maxGain);
          const delta = nextGain - eq.gains[target];
          if (Math.abs(delta) < .2) return null;
          const heading = item.kind === 'peak' ? 'Выраженный пик' : 'Глубокий провал';
          const detail = 'Отклик ' + (item.levelDb > 0 ? '+' : '') + item.levelDb.toFixed(1) + ' dB · ориентир для B' + (target + 1) + ': ' + (delta > 0 ? '+' : '') + delta.toFixed(1) + ' dB';
          return h('div.eq-issue', h('div.grow', h('strong', heading + ' · ' + fmtHz(item.frequency) + ' Hz'), h('div.tiny.muted', detail)),
            h('button.chip', { type:'button', onclick: () => { selectedBand = target; eq.setGain(target, nextGain); updateSelectedBand(); updateSliders(); requestAnimationFrame(drawGraph); } }, 'Применить к B' + (target + 1)));
        }).filter(Boolean);
        issuePanel.replaceChildren(
          h('div.eq-issues-head', h('strong', 'Анализ отклика'), h('span.tiny.muted', 'Предложения не применяются автоматически')),
          ...(recommendations.length ? recommendations : [h('div.tiny.muted', issues.length ? 'Для найденных отклонений нет подходящей активной полосы.' : 'Выраженных локальных пиков или провалов не обнаружено.')])
        );
      }
      graphCacheKey = cacheKey;
    }
    const { individualDb, totalDb, conflictSpans, activeBands, interaction } = graphSnapshot;
    c.clearRect(0, 0, canvasWidth, H); c.drawImage(getGraphGrid(canvasWidth, H, d), 0, 0); c.lineWidth = d;
    c.save(); c.beginPath(); c.rect(0, 0, W, H); c.clip();
    const xAt = (f) => Math.log(f / EQ.minF) / Math.log(EQ.maxF / EQ.minF) * W;
    // Янтарные зоны отмечают частоты, где активные полосы одновременно
    // усиливают и ослабляют сигнал и частично компенсируют друг друга.
    if (conflictSpans.length) {
      c.save(); c.fillStyle = 'rgba(255,176,64,.105)';
      for (const [start, end] of conflictSpans) {
        const x1 = start / (graphPoints - 1) * W, x2 = (end + 1) / (graphPoints - 1) * W;
        c.fillRect(x1, 0, Math.max(1, x2 - x1), H);
      }
      c.restore();
    }
    const st = getComputedStyle(document.documentElement);
    const colorA = st.getPropertyValue('--a').trim(), colorB = st.getPropertyValue('--b').trim();
    const nextGradientKey = W + ':' + colorA + ':' + colorB;
    if (!graphGradient || graphGradientKey !== nextGradientKey) {
      graphGradient = c.createLinearGradient(0, 0, W, 0);
      graphGradient.addColorStop(0, colorA); graphGradient.addColorStop(1, colorB);
      graphGradientKey = nextGradientKey;
    }
    const grad = graphGradient;
    individualDb.forEach((responseDb, band) => {
      const active = activeBands[band];
      const color = band % 2 ? colorB : colorA;
      const pathKey = [W, H, graphRangeDb, eq.enabled, eq.soloBand, eq.freqs[band], eq.gains[band], eq.q[band], eq.types[band], eq.slopes[band], eq.bypassed[band]].join(':');
      let cachedPath = bandCurvePaths[band];
      if (!cachedPath || cachedPath.key !== pathKey) {
        const strokePath = new Path2D();
        traceSmoothCurve(strokePath, responseDb, (db) => projectResponseY(db, H), W);
        const fillPath = new Path2D(strokePath);
        fillPath.lineTo(W, H / 2); fillPath.lineTo(0, H / 2); fillPath.closePath();
        cachedPath = bandCurvePaths[band] = { key:pathKey, stroke:strokePath, fill:fillPath };
      }
      if (band === selectedBand) {
        c.save(); c.globalAlpha = active ? .13 : .035; c.fillStyle = color;
        c.fill(cachedPath.fill); c.restore();
      }
      c.strokeStyle = band === selectedBand ? color : 'rgba(255,255,255,.32)'; c.lineCap = 'round'; c.lineJoin = 'round';
      c.globalAlpha = band === selectedBand ? (active ? 1 : .38) : (active ? .52 : .16);
      c.lineWidth = band === selectedBand ? 2.1 * d : .9 * d;
      if (!active) c.setLineDash([3 * d, 4 * d]);
      c.stroke(cachedPath.stroke); c.setLineDash([]); c.globalAlpha = 1;
    });
    // Cache the aggregate, counterfactual and phase paths for this response snapshot.
    // Selection/theme redraws reuse the full 1024-point geometry instead of rebuilding it.
    const responsePathKey = `${W}:${H}:${graphRangeDb}`;
    let responsePaths = graphSnapshot.responsePaths;
    if (!responsePaths || responsePaths.key !== responsePathKey) {
      const totalPath = new Path2D();
      traceSmoothCurve(totalPath, totalDb, (db) => projectResponseY(db, H), W);
      const totalFillPath = new Path2D(totalPath); totalFillPath.lineTo(W, H / 2); totalFillPath.lineTo(0, H / 2); totalFillPath.closePath();
      const withoutPath = new Path2D();
      traceSmoothCurve(withoutPath, interaction.withoutSelectedDb, (db) => projectResponseY(db, H), W);
      responsePaths = graphSnapshot.responsePaths = { key:responsePathKey, totalPath, totalFillPath, withoutPath, phasePath:null, phaseLimit:180 };
    }
    c.strokeStyle = grad; c.lineWidth = 2.5 * d; c.lineCap = 'round'; c.lineJoin = 'round'; c.stroke(responsePaths.totalPath); c.globalAlpha = .16; c.fillStyle = grad; c.fill(responsePaths.totalFillPath); c.globalAlpha = 1;
    // Контрфактическая АЧХ: результат при обходе выбранной полосы.
    if (eq.enabled && !eq.bypassed[selectedBand] && (eq.soloBand == null || eq.soloBand === selectedBand)) {
      c.strokeStyle = 'rgba(255,255,255,.9)'; c.lineWidth = 1.35 * d; c.setLineDash([6 * d, 4 * d]); c.stroke(responsePaths.withoutPath); c.setLineDash([]);
    }
    if (showPhase) {
      if (!responsePaths.phasePath) {
        let phaseLimit = 180;
        for (const value of graphSnapshot.phase) phaseLimit = Math.max(phaseLimit, Math.abs(value * 180 / Math.PI));
        phaseLimit = Math.min(1440, Math.ceil(phaseLimit / 90) * 90);
        const phasePath = new Path2D();
        traceSmoothCurve(phasePath, graphSnapshot.phase, (radians) => H / 2 - clamp(radians * 180 / Math.PI, -phaseLimit, phaseLimit) / phaseLimit * (H / 2), W);
        responsePaths.phasePath = phasePath; responsePaths.phaseLimit = phaseLimit;
      }
      const phaseLimit = responsePaths.phaseLimit;
      c.save(); c.strokeStyle = 'rgba(255,255,255,.86)'; c.lineWidth = 1.55 * d; c.setLineDash([5 * d, 4 * d]); c.stroke(responsePaths.phasePath); c.setLineDash([]);
      c.strokeStyle = 'rgba(255,255,255,.18)'; c.beginPath(); c.moveTo(0, H / 2); c.lineTo(W, H / 2); c.stroke();
      c.font = `${9 * d}px Segoe UI, sans-serif`; c.fillStyle = 'rgba(255,255,255,.72)'; c.textAlign = 'right';
      c.fillText(`+${Math.round(phaseLimit)}°`, W - 7 * d, 11 * d); c.fillText('0°', W - 7 * d, H / 2 - 3 * d); c.fillText(`−${Math.round(phaseLimit)}°`, W - 7 * d, H - 5 * d); c.textAlign = 'left'; c.restore();
    }

    lastDrawSignature = drawSignature;
    eq.freqs.forEach((freq, i) => { const x = Math.log(freq / EQ.minF) / Math.log(EQ.maxF / EQ.minF) * W; const gainless = ['bandpass','allpass'].includes(eq.types[i]); const y = H / 2 - (gainless ? 0 : clamp(eq.gains[i], -graphRangeDb, graphRangeDb) / (2 * graphRangeDb)) * H; c.beginPath(); c.arc(x, y, (i === selectedBand ? 8 : 5) * d, 0, Math.PI * 2); c.fillStyle = '#fff'; c.fill(); c.lineWidth = (i === selectedBand ? 2.8 : 1.6) * d; c.strokeStyle = i % 2 ? st.getPropertyValue('--b') : st.getPropertyValue('--a'); c.stroke(); });
    const selectedType = eq.types[selectedBand];
    if (['peaking','notch'].includes(selectedType)) {
      const center = eq.freqs[selectedBand], halfOctaves = qToOctaves(eq.q[selectedBand]) / 2;
      const leftFreq = Math.max(EQ.minF, center / Math.pow(2, halfOctaves)), rightFreq = Math.min(EQ.maxF, center * Math.pow(2, halfOctaves));
      const leftX = xAt(leftFreq), rightX = xAt(rightFreq), centerX = xAt(center), handleY = H / 2 - (clamp(eq.gains[selectedBand], -graphRangeDb, graphRangeDb) / (2 * graphRangeDb)) * H;
      c.fillStyle = 'rgba(255,255,255,.055)'; c.fillRect(leftX, 0, Math.max(0, rightX - leftX), H);
      c.strokeStyle = 'rgba(255,255,255,.48)'; c.lineWidth = 1 * d; c.setLineDash([3 * d, 4 * d]);
      for (const x of [leftX, rightX]) { c.beginPath(); c.moveTo(x, 0); c.lineTo(x, H); c.stroke(); }
      c.setLineDash([]); c.strokeStyle = 'rgba(255,255,255,.7)'; c.lineWidth = 1.4 * d;
      for (const x of [leftX, rightX]) { c.beginPath(); c.arc(x, handleY, 5 * d, 0, Math.PI * 2); c.fillStyle = 'rgba(20,20,28,.9)'; c.fill(); c.stroke(); }
      c.fillStyle = 'rgba(255,255,255,.72)'; c.font = `${9 * d}px Segoe UI, sans-serif`; c.textAlign = 'center'; c.fillText(`Q ${eq.q[selectedBand].toFixed(2)}`, centerX, Math.max(12 * d, handleY - 13 * d)); c.textAlign = 'left';
    }
    c.restore();
    if (hoverOverlayDirty) requestAnimationFrame(drawHoverOverlay);
  };
  let selectedBand = 0, dragBand = null, copiedBand = null, graphSnapshot = null, hoverIndex = null;
  let pendingGraphPointer = null, hoverReadoutIndex = -1, hoverReadoutBand = -1, hoverReadoutSnapshot = null, hoverReadoutPhase = null;
  const graphReadout = h('div.eq-readout', 'Наведите на график, чтобы увидеть вклад выбранной полосы.');
  let issueSignature = null;
  const issuePanel = h('div.eq-issues', h('div.eq-issues-head', h('strong', 'Анализ отклика'), h('span.tiny.muted', 'Предложения не применяются автоматически')), h('div.eq-issues-empty.tiny.muted', 'Подготовка анализа отклика…'));
  // Use the live canvas content box, not a ResizeObserver snapshot: during a window resize
  // the observer can run before the final layout frame. clientWidth/Height also exclude borders.
  const graphContentRect = () => {
    const rect = canvas.getBoundingClientRect(), style = getComputedStyle(canvas);
    const borderLeft = parseFloat(style.borderLeftWidth) || 0, borderRight = parseFloat(style.borderRightWidth) || 0;
    const borderTop = parseFloat(style.borderTopWidth) || 0, borderBottom = parseFloat(style.borderBottomWidth) || 0;
    const paddingLeft = parseFloat(style.paddingLeft) || 0, paddingRight = parseFloat(style.paddingRight) || 0;
    const paddingTop = parseFloat(style.paddingTop) || 0, paddingBottom = parseFloat(style.paddingBottom) || 0;
    return { left:rect.left + borderLeft + paddingLeft, top:rect.top + borderTop + paddingTop,
      width:Math.max(1, rect.width - borderLeft - borderRight - paddingLeft - paddingRight),
      height:Math.max(1, rect.height - borderTop - borderBottom - paddingTop - paddingBottom) };
  };
  const graphValues = (event) => {
    const rect = graphContentRect();
    return { x:clamp((event.clientX - rect.left) / rect.width, 0, 1), y:clamp((event.clientY - rect.top) / rect.height, 0, 1) };
  };
  const qHandleXs = (band) => { const center = eq.freqs[band], half = qToOctaves(eq.q[band]) / 2; return [center / Math.pow(2, half), center * Math.pow(2, half)].map((f) => clamp(Math.log(f / EQ.minF) / Math.log(EQ.maxF / EQ.minF), 0, 1)); };
  const bandLegend = h('div.eq-band-legend');
  const updateSelectedBand = () => {
    selectedBand = clamp(selectedBand, 0, Math.max(0, eq.gains.length - 1));
    s.el.querySelectorAll('.band').forEach((band, i) => band.classList.toggle('selected', i === selectedBand));
    bandLegend.querySelectorAll('button').forEach((button, i) => { button.classList.toggle('on', i === selectedBand); button.setAttribute('aria-pressed', String(i === selectedBand)); });
  };
  const renderBandLegend = () => bandLegend.replaceChildren(...Array.from({ length: eq.gains.length }, (_, i) => h('button.eq-band-chip', {
    type: 'button', title: `Выбрать полосу B${i + 1}; Shift + щелчок по точке графика включает или отключает BYP`,
    'aria-pressed': String(i === selectedBand),
    onclick: () => { selectedBand = i; updateSelectedBand(); canvas.focus(); requestAnimationFrame(drawGraph); }
  }, `B${i + 1}`)));
  canvas.addEventListener('dblclick', (event) => {
    const pt = graphValues(event);
    const nearest = eq.freqs.map((freq, i) => ({
      i, x: Math.log(freq / EQ.minF) / Math.log(EQ.maxF / EQ.minF),
      y: ['bandpass','allpass'].includes(eq.types[i]) ? .5 : .5 - clamp(eq.gains[i], -graphRangeDb, graphRangeDb) / (2 * graphRangeDb)
    })).map((point) => ({ ...point, distance: Math.hypot((point.x - pt.x) * Math.max(1, canvas.clientWidth), (point.y - pt.y) * canvas.clientHeight) }))
      .sort((a, b) => a.distance - b.distance)[0];
    if (!nearest || nearest.distance > 22) {
      const frequency = EQ.minF * Math.pow(EQ.maxF / EQ.minF, pt.x);
      const gain = clamp((0.5 - pt.y) * 2 * graphRangeDb, -EQ.maxGain, EQ.maxGain);
      const created = eq.addBand(frequency, gain);
      if (created < 0) { toast('Достигнут лимит: максимум ' + EQ.maxBands + ' полос.', { error: true }); return; }
      selectedBand = created; render(); updateSelectedBand(); canvas.focus();
      toast('Создана полоса B' + (created + 1) + '.');
      return;
    }
    selectedBand = nearest.i; eq.resetBand(nearest.i); updateSelectedBand(); updateSliders();
    toast('Полоса B' + (nearest.i + 1) + ' сброшена.');
  });
  canvas.addEventListener('contextmenu', (event) => {
    const pt = graphValues(event);
    const nearest = eq.freqs.map((freq, i) => ({
      i, x: Math.log(freq / EQ.minF) / Math.log(EQ.maxF / EQ.minF),
      y: ['lowpass','highpass'].includes(eq.types[i]) ? .5 : .5 - clamp(eq.gains[i], -graphRangeDb, graphRangeDb) / (2 * graphRangeDb)
    })).map((point) => ({ ...point, distance: Math.hypot((point.x - pt.x) * Math.max(1, canvas.clientWidth), (point.y - pt.y) * canvas.clientHeight) }))
      .sort((a, b) => a.distance - b.distance)[0];
    if (!nearest || nearest.distance > 22) return;
    event.preventDefault(); selectedBand = nearest.i; eq.resetBand(nearest.i);
    updateSelectedBand(); updateSliders(); canvas.focus();
    toast('Полоса B' + (nearest.i + 1) + ' сброшена.');
  });
  canvas.addEventListener('pointerdown', (event) => {
    if (event.button !== undefined && event.button !== 0) return;
    const pt = graphValues(event);
    if (['peaking','notch'].includes(eq.types[selectedBand])) {
      const handles = qHandleXs(selectedBand), widthPx = Math.max(1, canvas.clientWidth);
      const handleIndex = handles.map((x, i) => ({ i, distance: Math.abs(x - pt.x) * widthPx })).sort((a, b) => a.distance - b.distance)[0];
      if (handleIndex.distance <= 14) {
        dragBand = selectedBand; canvas.dataset.dragMode = 'q-width'; canvas.dataset.qHandle = String(handleIndex.i); canvas.setPointerCapture(event.pointerId); canvas.classList.add('dragging'); return;
      }
    }
    const hit = eq.freqs.map((freq, i) => ({ i, x: Math.log(freq / EQ.minF) / Math.log(EQ.maxF / EQ.minF), y: ['lowpass','highpass'].includes(eq.types[i]) ? .5 : .5 - clamp(eq.gains[i], -graphRangeDb, graphRangeDb) / (2 * graphRangeDb) }))
      .sort((a, b) => Math.hypot((a.x - pt.x) * Math.max(1, canvas.clientWidth), (a.y - pt.y) * canvas.clientHeight) - Math.hypot((b.x - pt.x) * Math.max(1, canvas.clientWidth), (b.y - pt.y) * canvas.clientHeight))[0];
    if (!hit || Math.hypot((hit.x - pt.x) * Math.max(1, canvas.clientWidth), (hit.y - pt.y) * canvas.clientHeight) > 18) return;
    if (event.shiftKey) { selectedBand = hit.i; eq.setBypass(hit.i, !eq.bypassed[hit.i]); updateSelectedBand(); updateSliders(); return; }
    selectedBand = hit.i; dragBand = hit.i; updateSelectedBand(); canvas.setPointerCapture(event.pointerId); canvas.classList.add('dragging');
    const values = { freq:EQ.minF * Math.pow(EQ.maxF / EQ.minF, pt.x) };
    if (!event.altKey && !['bandpass','allpass'].includes(eq.types[dragBand])) values.gain = clamp((0.5 - pt.y) * 2 * graphRangeDb, -EQ.maxGain, EQ.maxGain);
    eq.setBandParams(dragBand, values);
    canvas.dataset.dragMode = event.altKey ? 'q' : 'curve'; canvas.dataset.dragStartY = String(event.clientY); canvas.dataset.dragStartQ = String(eq.q[dragBand]);
  });
  // Pointer events can arrive much faster than the display refresh rate.
  // Keep only the newest coordinates and process them once in the analyzer RAF.
  canvas.addEventListener('pointermove', (event) => {
    pendingGraphPointer = { clientX:event.clientX, clientY:event.clientY };
  });
  const processGraphPointer = () => {
    const pointer = pendingGraphPointer;
    if (!pointer) return;
    pendingGraphPointer = null;
    // Resolve against the current content box once per display frame. This stays
    // correct while the native window is resizing, moving between displays or scrolling.
    const pt = graphValues(pointer);
    if (dragBand == null) {
      if (!graphSnapshot) return;
      const index = Math.max(0, Math.min(graphPoints - 1, Math.round(pt.x * (graphPoints - 1))));
      if (hoverIndex !== index) { hoverIndex = index; hoverOverlayDirty = true; }
      if (hoverReadoutIndex !== index || hoverReadoutBand !== selectedBand || hoverReadoutSnapshot !== graphSnapshot || hoverReadoutPhase !== showPhase) {
        const frequency = freqs[index], data = graphSnapshot.interaction;
        const bandDb = data.bandDb[selectedBand][index], totalDb = data.totalDb[index], withoutDb = data.withoutSelectedDb[index], cancelDb = data.cancellationDb[index];
        const signed = (value) => `${value >= 0 ? '+' : ''}${value.toFixed(1)}`;
        const phaseText = showPhase && graphSnapshot.phase ? `  ·  фаза: ${(graphSnapshot.phase[index] * 180 / Math.PI).toFixed(1)}°` : '';
        const readout = `${fmtHz(frequency)} Hz  ·  B${selectedBand + 1}: ${signed(bandDb)} dB  ·  итог: ${signed(totalDb)} dB  ·  без B${selectedBand + 1}: ${signed(withoutDb)} dB  ·  компенсация: ${cancelDb.toFixed(1)} dB${phaseText}`;
        if (graphReadout.textContent !== readout) graphReadout.textContent = readout;
        hoverReadoutIndex = index; hoverReadoutBand = selectedBand; hoverReadoutSnapshot = graphSnapshot; hoverReadoutPhase = showPhase;
      }
      return;
    }
    if (canvas.dataset.dragMode === 'q-width') { const center = Math.log(eq.freqs[dragBand] / EQ.minF) / Math.log(EQ.maxF / EQ.minF); const halfOctaves = Math.max(.005, Math.abs(pt.x - center) * Math.log(EQ.maxF / EQ.minF) / Math.LN2); eq.setBandParams(dragBand, { q:octavesToQ(halfOctaves * 2) }); } else { const values = { freq:EQ.minF * Math.pow(EQ.maxF / EQ.minF, pt.x) }; if (canvas.dataset.dragMode === 'q') { const delta = Number(canvas.dataset.dragStartY) - pointer.clientY; values.q = Number(canvas.dataset.dragStartQ) * Math.exp(delta * 0.012); } else if (!['bandpass','allpass'].includes(eq.types[dragBand])) values.gain = clamp((0.5 - pt.y) * 2 * graphRangeDb, -EQ.maxGain, EQ.maxGain); eq.setBandParams(dragBand, values); }
  };
  canvas.addEventListener('pointerleave', () => { pendingGraphPointer = null; hoverIndex = null; hoverReadoutIndex = -1; hoverReadoutSnapshot = null; hoverOverlayDirty = true; graphReadout.textContent = 'Наведите на график, чтобы увидеть вклад выбранной полосы.'; });
  canvas.addEventListener('wheel', (event) => { if (!event.shiftKey || ['lowpass','highpass','lowshelf','highshelf'].includes(eq.types[selectedBand])) return; event.preventDefault(); eq.setQ(selectedBand, eq.q[selectedBand] * Math.exp(-Math.sign(event.deltaY) * .08)); }, { passive: false });
  canvas.addEventListener('keydown', (event) => {
    const i = selectedBand, type = eq.types[i], fine = event.shiftKey ? 0.25 : 1;
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'c') { event.preventDefault(); copiedBand = eq.copyBand(i); toast('Полоса B' + (i + 1) + ' скопирована.'); return; }
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'v') { event.preventDefault(); if (!copiedBand) { toast('Сначала скопируйте полосу сочетанием Ctrl+C.', { error: true }); return; } eq.pasteBand(i, copiedBand); updateSliders(); toast('Настройки вставлены в B' + (i + 1) + '.'); return; }
    if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') { event.preventDefault(); const direction = event.key === 'ArrowRight' ? 1 : -1; eq.setFreq(i, eq.freqs[i] * Math.pow(2, direction * .08 * fine)); }
    else if ((event.key === 'ArrowUp' || event.key === 'ArrowDown') && event.shiftKey && !['lowpass','highpass','lowshelf','highshelf'].includes(type)) { event.preventDefault(); eq.setQ(i, eq.q[i] * Math.exp((event.key === 'ArrowUp' ? 1 : -1) * .12)); }
    else if (event.key === 'ArrowUp' || event.key === 'ArrowDown') { if (['bandpass','allpass'].includes(type)) return; event.preventDefault(); eq.setGain(i, eq.gains[i] + (event.key === 'ArrowUp' ? 1 : -1) * fine); }
    else if (event.key === '[' || event.key === ']') { event.preventDefault(); selectedBand = (i + (event.key === ']' ? 1 : eq.gains.length - 1)) % eq.gains.length; updateSelectedBand(); updateSliders(); }
    else if (event.key.toLowerCase() === 'b') { event.preventDefault(); eq.setBypass(i, !eq.bypassed[i]); updateSliders(); }
    else if (event.key.toLowerCase() === 's') { event.preventDefault(); eq.setSolo(i); updateSliders(); }
    else if (event.key === 'Home') { event.preventDefault(); eq.resetBand(i); updateSliders(); toast('Полоса B' + (i + 1) + ' сброшена.'); }
  });
  const endGraphDrag = () => { dragBand = null; canvas.classList.remove('dragging'); delete canvas.dataset.dragMode; delete canvas.dataset.dragStartY; delete canvas.dataset.dragStartQ; delete canvas.dataset.qHandle; };
  canvas.addEventListener('pointerup', endGraphDrag); canvas.addEventListener('pointercancel', endGraphDrag);
  const outputValue = h('div.tiny.muted', `${eq.outputGain > 0 ? '+' : ''}${eq.outputGain.toFixed(1)} dB`);
  const outputSlider = h('input', { type: 'range', min: -18, max: 18, step: .5, value: eq.outputGain, 'aria-label': 'Выходной уровень', oninput: (e) => eq.setOutputGain(Number(e.target.value)) });
  const outputControl = h('div.group', h('div.gh', 'Выходной уровень'), h('div.rowi', h('div.grow', outputValue), outputSlider));
  const addBandButton = h('button.btn.sm.eq-add-band', { type: 'button', title: 'Добавить новую точку эквалайзера', onclick: () => { const created = eq.addBand(); if (created < 0) { toast('Достигнут лимит: максимум ' + EQ.maxBands + ' полос.', { error: true }); return; } selectedBand = created; render(); updateSelectedBand(); canvas.focus(); toast('Создана полоса B' + (created + 1) + '.'); } }, icon('plus', 14), 'Добавить точку');
  const addCutPoint = (type) => {
    const lowCut = type === 'highpass', frequency = lowCut ? 80 : 12000;
    const created = eq.addBand(frequency, 0, { type:lowCut ? 'highpass' : 'lowpass', slope:24 });
    if (created < 0) { toast('Достигнут лимит: максимум ' + EQ.maxBands + ' полос.', { error:true }); return; }
    selectedBand = created; render(); updateSelectedBand(); canvas.focus();
    toast((lowCut ? 'Low-cut' : 'High-cut') + ' · 24 dB/oct добавлен в B' + (created + 1) + '.');
  };
  const lowCutButton = h('button.btn.sm.eq-add-cut', { type:'button', title:'Добавить Low-cut (High-pass), 80 Hz, 24 dB/oct', onclick:() => addCutPoint('highpass') }, 'Low-cut');
  const highCutButton = h('button.btn.sm.eq-add-cut', { type:'button', title:'Добавить High-cut (Low-pass), 12 kHz, 24 dB/oct', onclick:() => addCutPoint('lowpass') }, 'High-cut');
  const removeBandButton = h('button.btn.sm.eq-remove-band', { type: 'button', title: 'Удалить выбранную точку', onclick: () => { if (!eq.removeBand(selectedBand)) { toast('Нельзя удалить последнюю полосу.', { error: true }); return; } selectedBand = Math.min(selectedBand, eq.gains.length - 1); render(); updateSelectedBand(); canvas.focus(); toast('Точка эквалайзера удалена.'); } }, icon('minus', 14), 'Удалить выбранную');
  const resetButton = h('button.btn.sm.danger.eq-reset', { type: 'button', onclick: () => { eq.reset(); selectedBand = 0; updateSliders(); toast('Эквалайзер возвращён к плоскому профилю.'); } }, 'Сбросить настройки');
  const abA = h('button.chip', { type: 'button', 'aria-label': 'Загрузить сохранённое состояние A', onclick: () => eq.selectAB('A') }, 'A · пусто');
  const abB = h('button.chip', { type: 'button', 'aria-label': 'Загрузить сохранённое состояние B', onclick: () => eq.selectAB('B') }, 'B · пусто');
  const abSaveA = h('button.chip', { type: 'button', 'aria-label': 'Сохранить текущие настройки в слот A', onclick: () => eq.captureAB('A') }, 'Сохранить A');
  const abSaveB = h('button.chip', { type: 'button', 'aria-label': 'Сохранить текущие настройки в слот B', onclick: () => eq.captureAB('B') }, 'Сохранить B');
  const abControls = h('div.group.eq-ab', h('div.gh', 'Сравнение настроек A/B'), h('div.eq-ab-buttons', abA, abB, abSaveA, abSaveB));
  const updateAB = () => {
    abA.disabled = !eq.abSnapshots.A; abB.disabled = !eq.abSnapshots.B;
    abA.textContent = eq.abSnapshots.A ? 'A · сохранено' : 'A · пусто';
    abB.textContent = eq.abSnapshots.B ? 'B · сохранено' : 'B · пусто';
    abA.title = eq.abSnapshots.A ? 'Загрузить сохранённую конфигурацию A' : 'Слот A ещё не сохранён';
    abB.title = eq.abSnapshots.B ? 'Загрузить сохранённую конфигурацию B' : 'Слот B ещё не сохранён';
    abSaveA.textContent = eq.abSnapshots.A ? 'Перезаписать A' : 'Сохранить A';
    abSaveB.textContent = eq.abSnapshots.B ? 'Перезаписать B' : 'Сохранить B';
    abA.classList.toggle('on', eq.abActive === 'A'); abB.classList.toggle('on', eq.abActive === 'B');
    abSaveA.classList.toggle('on', !!eq.abSnapshots.A); abSaveB.classList.toggle('on', !!eq.abSnapshots.B);
  };
  updateAB();
  const eqStatus = h('div.grow', eq.enabled ? 'Эквалайзер включён' : 'Эквалайзер выключен');
  const buildPresetList = () => h('div.presets', [...eq.allPresets.map((p) => h('button.chip' + (eq.presetName === p.name ? '.on' : ''), { onclick: () => eq.applyPreset(p.name) }, p.name,
    eq.isUser(p.name) ? h('span.x', { title: 'Сохранить текущие настройки в этот пресет', onclick: (e) => { e.stopPropagation(); if (eq.saveUserPreset(p.name)) toast(`Пресет «${p.name}» обновлён.`); } }, icon('save', 12),
      h('span.x', { title: 'Удалить', onclick: (e) => { e.stopPropagation(); eq.deleteUserPreset(p.name); toast(`Пресет «${p.name}» удалён.`); } }, icon('x', 12))) : null)),
    h('button.chip', { onclick: async () => { const n = await promptDialog({ title: 'Сохранить пресет', placeholder: 'Название пресета' }); if (n != null && !eq.saveUserPreset(n)) toast('Это имя занято встроенным пресетом или пустое.', { error: true }); } }, icon('plus', 13), 'Сохранить свой'),
    h('button.chip', { onclick: async () => { try { await api().writeClipboard(eq.exportSettingsJSON()); toast('Настройки эквалайзера скопированы в JSON.'); } catch { toast('Не удалось скопировать настройки.', { error: true }); } } }, icon('copy', 13), 'Экспорт JSON'),
    h('button.chip', { onclick: async () => { const raw = await promptDialog({ title: 'Импорт настроек эквалайзера', placeholder: 'Вставьте JSON конфигурации' }); if (raw == null) return; if (!eq.importSettingsJSON(raw)) { toast('JSON не распознан или содержит некорректные параметры.', { error: true }); return; } selectedBand = Math.min(selectedBand, eq.gains.length - 1); render(); toast('Настройки эквалайзера импортированы.'); } }, icon('download', 13), 'Импорт JSON')]);
  let presetListEl = null, presetSignature = '';
  const getPresetSignature = () => eq.userPresets.map((p) => p.name).join('|');
  const render = () => {
    selectedBand = clamp(selectedBand, 0, Math.max(0, eq.gains.length - 1));
    const bands = h('div.bands', Array.from({ length: eq.gains.length }, (_, i) => {
      const [lo, hi] = eq.freqRange(i); const bandPass = eq.types[i] === 'bandpass'; const gainless = bandPass || eq.types[i] === 'allpass'; const sl = vslider(eq.gains[i], (v) => eq.setGain(i, v)); sl.hidden = gainless;
      const fr = h('input', { type: 'range', min: 0, max: 1000, value: Math.round(1000 * Math.log(eq.freqs[i] / lo) / Math.log(hi / lo)), oninput: (e) => eq.setFreq(i, lo * Math.pow(hi / lo, e.target.value / 1000)) });
      const q = h('input', { type: 'range', min: 0, max: 1000, title: 'Ширина полосы · октавы', value: Math.round(1000 * (qToOctaves(EQ.minQ) - qToOctaves(eq.q[i])) / (qToOctaves(EQ.minQ) - qToOctaves(EQ.maxQ))), oninput: (e) => { const width = qToOctaves(EQ.minQ) - Number(e.target.value) / 1000 * (qToOctaves(EQ.minQ) - qToOctaves(EQ.maxQ)); eq.setQ(i, octavesToQ(width)); } });
      const showQ = !['lowshelf', 'highshelf', 'lowpass', 'highpass'].includes(eq.types[i]);
      const type = h('select.filter-type', { title: 'Тип фильтра', onchange: (e) => eq.setType(i, e.target.value) },
        ...[['peaking','Bell'],['lowshelf','Low shelf'],['highshelf','High shelf'],['notch','Notch'],['bandpass','Band-pass'],['allpass','All-pass'],['lowpass','Low-pass'],['highpass','High-pass']].map(([v,n]) => h('option', { value:v }, n)));
      type.value = eq.types[i];
      const slope = h('select.filter-slope', { title: 'Крутизна спада', onchange: (e) => eq.setSlope(i, Number(e.target.value)) },
        ...[12,24,36,48].map((v) => h('option', { value:String(v) }, `${v} dB/oct`)));
      slope.value = String(eq.slopes[i]); slope.hidden = !['lowpass','highpass'].includes(eq.types[i]);
      return h('div.band' + (selectedBand === i ? '.selected' : ''), h('button.band-head', { type: 'button', title: `Выбрать полосу B${i+1}`, onclick: () => { selectedBand = i; updateSelectedBand(); canvas.focus(); } }, h('span.band-number', `B${i+1}`), h('div.db', bandPass ? 'BPF' : (eq.gains[i] > 0 ? '+' : '') + eq.gains[i].toFixed(1) + ' dB')), h('div.band-actions',
        h('button.band-toggle.band-bypass' + (eq.bypassed[i] ? '.active' : ''), { title: eq.bypassed[i] ? 'Включить полосу' : 'Обойти полосу', 'aria-pressed': String(eq.bypassed[i]), onclick: () => eq.setBypass(i, !eq.bypassed[i]) }, 'BYP'),
        h('button.band-toggle.band-solo' + (eq.soloBand === i ? '.active' : ''), { title: eq.soloBand === i ? 'Отключить Solo' : 'Прослушать только эту полосу', 'aria-pressed': String(eq.soloBand === i), onclick: () => eq.setSolo(i) }, 'S'),
        h('button.band-toggle.band-reset', { title: `Сбросить параметры полосы B${i+1}`, 'aria-label': `Сбросить полосу B${i+1}`, onclick: () => { eq.resetBand(i); selectedBand = i; updateSliders(); canvas.focus(); toast('Полоса B' + (i + 1) + ' сброшена.'); } }, icon('rotate-ccw', 13))),
        sl, type, slope,
        h('div.band-values',
          h('label.band-value', h('span', 'Частота · Hz'), h('input.band-number.band-freq', { type: 'number', min: lo.toFixed(1), max: hi.toFixed(1), step: '1', value: Math.round(eq.freqs[i]), onchange: (e) => eq.setFreq(i, Number(e.target.value)) })),
          (() => { const gain = h('label.band-value', h('span', 'Усиление · dB'), h('input.band-number.band-gain', { type: 'number', min: -EQ.maxGain, max: EQ.maxGain, step: '0.1', value: eq.gains[i].toFixed(1), onchange: (e) => eq.setGain(i, Number(e.target.value)) })); gain.hidden = gainless; return gain; })(),
          h('label.band-value.band-q-value', { hidden: !showQ }, h('span', 'Q'), h('input.band-number.band-q', { type: 'number', min: EQ.minQ, max: EQ.maxQ, step: '0.05', value: eq.q[i].toFixed(2), onchange: (e) => eq.setQ(i, Number(e.target.value)) }))),
        h('div.band-param-controls', h('div.band-param.band-frequency', h('div.band-param-heading', h('span.lbl2', 'ЧАСТОТА'), h('span.hz', fmtHz(eq.freqs[i]) + ' Hz')), fr), h('div.band-param.band-q', h('div.band-param-heading', h('span.lbl2.q-label', { hidden: !showQ }, 'Q'), h('span.qvalue', { hidden: !showQ }, `Q ${eq.q[i].toFixed(2)} · ${qToOctaves(eq.q[i]).toFixed(2)} oct`)), q)));
    }));
    renderBandLegend();
    s.setBody([
      h('div.group.eq-toolbar', h('div.rowi', icon('eq', 20), eqStatus, toggle(eq.enabled, (v) => eq.setEnabled(v))), addBandButton, lowCutButton, highCutButton, removeBandButton, resetButton),
      outputControl, abControls, h('div.eq-graph-wrap', h('div.eq-graph-toolbar', h('div.gh', 'Суммарная АЧХ и вклад полос'), h('div.eq-graph-actions', graphScaleControl, spectrumModeToggle, phaseToggle)), graphCanvasStack, spectrumSettingsPanel, graphReadout, levelMeterPanel, headroomPanel, issuePanel, h('div.eq-graph-key', h('span', 'Сплошная — итоговая АЧХ'), h('span', 'Пунктир — без выбранной полосы'), h('span.eq-conflict-key', 'Янтарный фон — встречные коррекции')), bandLegend),
      (presetListEl = buildPresetList()),
      bands, h('div.help', { style: { padding: 0 } }, 'До шестнадцати независимых полос: восемь стандартных точек и возможность добавлять/удалять свои. Bell, Low/High Shelf, Notch, Band-pass, All-pass, Low-pass и High-pass. Панель запаса по уровню рассчитывает риск превышения −1 dBFS без автоматического изменения громкости; цветная заливка выделяет вклад выбранной полосы; пунктир показывает итог без неё; янтарные зоны отмечают взаимную компенсацию; строка под графиком показывает точные значения под курсором; Shift + щелчок по маркеру переключает BYP; правый щелчок по точке сбрасывает только эту полосу; Home сбрасывает выбранную полосу; фазовая кривая учитывает выключенные и обойдённые полосы. Для Low/High-pass доступны реальные каскадные спады 12/24/36/48 дБ на октаву. BYP временно обходит выбранную полосу без изменения остальных настроек; S изолирует полосу для прослушивания. Частота, усиление и Q доступны через график и регуляторы. Нажмите заголовок карточки для выбора полосы; Ctrl+C копирует её параметры, Ctrl+V вставляет их в выбранную полосу.')]);
    renderedBandCount = eq.gains.length;
    presetSignature = getPresetSignature();
    updateSelectedBand();
    requestAnimationFrame(drawGraph);
  };
  let timer; const un = eq.onChange(() => { clearTimeout(timer); timer = setTimeout(() => { requestAnimationFrame(drawGraph); updateSliders(); }, 0); });
  let renderedBandCount = 0;
  const updateSliders = () => { if (renderedBandCount !== eq.gains.length) { render(); return; } const nextPresetSignature = getPresetSignature(); if (nextPresetSignature !== presetSignature && presetListEl?.isConnected) { const next = buildPresetList(); presetListEl.replaceWith(next); presetListEl = next; presetSignature = nextPresetSignature; } eqStatus.textContent = eq.enabled ? 'Эквалайзер включён' : 'Эквалайзер выключен'; updateAB(); outputSlider.value = eq.outputGain; outputValue.textContent = `${eq.outputGain > 0 ? '+' : ''}${eq.outputGain.toFixed(1)} dB`; s.el.querySelectorAll('.band').forEach((b, i) => { b.querySelector('.db').textContent = (eq.gains[i] > 0 ? '+' : '') + eq.gains[i].toFixed(1) + ' dB'; b.querySelector('.vslider').set(eq.gains[i]); b.querySelector('.hz').textContent = fmtHz(eq.freqs[i]) + ' Hz'; const showQ = !['lowshelf','highshelf','lowpass','highpass'].includes(eq.types[i]); const freqNumber = b.querySelector('.band-freq'), gainNumber = b.querySelector('.band-gain'), qNumber = b.querySelector('.band-q'); if (freqNumber) { const [minF, maxF] = eq.freqRange(i); freqNumber.min = minF.toFixed(1); freqNumber.max = maxF.toFixed(1); freqNumber.value = String(Math.round(eq.freqs[i])); } if (gainNumber) { gainNumber.value = eq.gains[i].toFixed(1); gainNumber.closest('.band-value').hidden = ['bandpass','allpass'].includes(eq.types[i]); } const gainSlider = b.querySelector('.vslider'); if (gainSlider) gainSlider.hidden = ['bandpass','allpass'].includes(eq.types[i]); if (qNumber) { qNumber.value = eq.q[i].toFixed(2); qNumber.closest('.band-q-value').hidden = !showQ; } b.querySelector('.filter-type').value = eq.types[i]; const qInput = b.querySelector('.band-q input[type=range]'); if (qInput) qInput.hidden = !showQ; const qValue = b.querySelector('.qvalue'), qLabel = b.querySelector('.q-label'); if (qValue) { qValue.hidden = !showQ; qValue.textContent = `Q ${eq.q[i].toFixed(2)} · ${qToOctaves(eq.q[i]).toFixed(2)} oct`; } if (qLabel) qLabel.hidden = !showQ; const slope = b.querySelector('.filter-slope'); if (slope) { slope.value = String(eq.slopes[i]); slope.hidden = !['lowpass','highpass'].includes(eq.types[i]); } const bypass = b.querySelector('.band-bypass'), solo = b.querySelector('.band-solo'); bypass?.classList.toggle('active', eq.bypassed[i]); bypass?.setAttribute('aria-pressed', String(eq.bypassed[i])); bypass && (bypass.title = eq.bypassed[i] ? 'Включить полосу' : 'Обойти полосу'); solo?.classList.toggle('active', eq.soloBand === i); solo?.setAttribute('aria-pressed', String(eq.soloBand === i)); solo && (solo.title = eq.soloBand === i ? 'Отключить Solo' : 'Прослушать только эту полосу'); const qv = b.querySelector('.qvalue'); if (qv) qv.textContent = `Q ${eq.q[i].toFixed(2)} · ${qToOctaves(eq.q[i]).toFixed(2)} oct`; const [lo, hi] = eq.freqRange(i); const ranges = b.querySelectorAll('input[type=range]'); if (ranges[0]) ranges[0].value = Math.round(1000 * Math.log(eq.freqs[i] / lo) / Math.log(hi / lo)); if (ranges[1]) ranges[1].value = Math.round(1000 * (qToOctaves(EQ.minQ) - qToOctaves(eq.q[i])) / (qToOctaves(EQ.minQ) - qToOctaves(EQ.maxQ))); });
    s.el.querySelectorAll('.presets .chip').forEach((c) => c.classList.toggle('on', c.firstChild?.textContent === eq.presetName)); updateSelectedBand(); };
  const spectrumContext = spectrumOverlay.getContext('2d');
  let spectrumWidth = 0, spectrumHeight = 0, spectrumDpr = 0, spectrumGradient = null;
  let spectrumThemeA = '#ffffff', spectrumThemeB = '#ffffff';
  const refreshSpectrumSize = () => {
    const rect = canvas.getBoundingClientRect(), stackRect = graphCanvasStack.getBoundingClientRect();
    const stackStyle = getComputedStyle(graphCanvasStack), d = devicePixelRatio || 1;
    if (!rect.width || !rect.height) { spectrumWidth = spectrumHeight = 0; return; }
    spectrumOverlay.style.left = (rect.left - stackRect.left - (parseFloat(stackStyle.borderLeftWidth) || 0)) + 'px';
    spectrumOverlay.style.top = (rect.top - stackRect.top - (parseFloat(stackStyle.borderTopWidth) || 0)) + 'px';
    spectrumOverlay.style.right = 'auto'; spectrumOverlay.style.bottom = 'auto';
    spectrumOverlay.style.width = rect.width + 'px'; spectrumOverlay.style.height = rect.height + 'px';
    spectrumDpr = d;
    spectrumWidth = Math.max(1, Math.round(rect.width * d));
    spectrumHeight = Math.max(1, Math.round(rect.height * d));
    if (spectrumOverlay.width !== spectrumWidth || spectrumOverlay.height !== spectrumHeight) {
      spectrumOverlay.width = spectrumWidth; spectrumOverlay.height = spectrumHeight;
    }
    spectrumGradient = null;
  };
  const refreshSpectrumTheme = () => {
    const styles = getComputedStyle(document.documentElement);
    spectrumThemeA = styles.getPropertyValue('--a').trim() || '#ffffff';
    spectrumThemeB = styles.getPropertyValue('--b').trim() || '#ffffff';
    spectrumGradient = null;
  };
  refreshSpectrumTheme();
  const drawSpectrumOverlay = () => {
    const d = devicePixelRatio || 1;
    if (!spectrumWidth || !spectrumHeight) return;
    // DPR can change when the window moves between monitors; avoid layout reads
    // in the hot path and only query geometry from ResizeObserver.
    if (d !== spectrumDpr) refreshSpectrumSize();
    const c = spectrumContext, canvasWidth = spectrumWidth, H = spectrumHeight, W = canvasWidth;
    c.clearRect(0, 0, canvasWidth, H);
    const postSpectrum = ctx.player.spectrum, preSpectrum = ctx.player.preEqSpectrum;
    const postBars = postSpectrum?.bars, preBars = preSpectrum?.bars, peakBars = postSpectrum?.peaks;
    const liveBars = spectrumMode === 'pre' ? preBars : postBars;
    if (!liveBars?.length) return;
    // The spectrum has its own persisted dBFS viewport, independent of the
    // response graph's ±6/12/18/24 dB scale and all EQ/DSP coordinates.
    const spectrumSensitivityDb = postSpectrum?.sensitivityDb ?? 0;
    const yAt = (v) => spectrumDbfsToY(spectrumLevelToDbfs(v, spectrumSensitivityDb), spectrumRangeDb, H);
    if (!spectrumGradient) {
      spectrumGradient = c.createLinearGradient(0, 0, W, 0);
      spectrumGradient.addColorStop(0, spectrumThemeA);
      spectrumGradient.addColorStop(1, spectrumThemeB);
    }
    c.save(); c.beginPath(); c.rect(0, 0, W, H); c.clip();
    c.beginPath(); traceSmoothCurve(c, liveBars, yAt, W);
    c.lineTo(W, H); c.lineTo(0, H); c.closePath(); c.globalAlpha = spectrumMode === 'compare' ? .09 : .13; c.fillStyle = spectrumGradient; c.fill(); c.globalAlpha = 1;
    const trace = (values, color, lineWidth, dash = []) => {
      if (!values?.length) return;
      c.beginPath(); traceSmoothCurve(c, values, yAt, W); c.strokeStyle = color; c.lineWidth = lineWidth * d;
      c.lineCap = 'round'; c.lineJoin = 'round';
      if (dash.length) c.setLineDash(dash.length === 2 ? [dash[0] * d, dash[1] * d] : dash);
      else c.setLineDash([]);
      c.stroke(); c.setLineDash([]);
    };
    if (spectrumMode === 'compare') { trace(postBars, spectrumThemeA, 1.7); trace(preBars, 'rgba(255,255,255,.9)', 1.25, [5,4]); }
    else trace(liveBars, 'rgba(255,255,255,.84)', 1.25);
    if (spectrumMode !== 'pre' && peakBars?.length) trace(peakBars, 'rgba(255,255,255,.42)', .8);
    c.font = (9 * d) + 'px Segoe UI, sans-serif'; c.fillStyle = 'rgba(255,255,255,.62)'; c.textAlign = 'right';
    for (const fraction of [0, 1 / 3, 2 / 3, 1]) {
      const dbfs = -spectrumRangeDb * fraction;
      const y = H * fraction;
      c.fillText(`${dbfs === 0 ? '0' : Number(dbfs.toFixed(1))} dBFS`, W - 7 * d, Math.max(10 * d, Math.min(H - 4 * d, y - 3 * d)));
    }
    c.textAlign = 'left'; c.restore();
  };
  // Cursor feedback is painted separately: moving the pointer must not repaint
  // the 1024-point EQ/phase curves or rebuild their cached DSP response.
  let hoverOverlayDirty = true;
  const hoverAccent = getComputedStyle(document.documentElement).getPropertyValue('--a').trim() || '#fff';
  const hoverContext = hoverOverlay.getContext('2d');
  let hoverWidth = 0, hoverHeight = 0, hoverDpr = 0;
  const refreshHoverOverlaySize = () => {
    const graphRect = canvas.getBoundingClientRect(), stackRect = graphCanvasStack.getBoundingClientRect();
    const stackStyle = getComputedStyle(graphCanvasStack), dpr = devicePixelRatio || 1;
    if (!graphRect.width || !graphRect.height) return;
    hoverOverlay.style.left = (graphRect.left - stackRect.left - (parseFloat(stackStyle.borderLeftWidth) || 0)) + 'px';
    hoverOverlay.style.top = (graphRect.top - stackRect.top - (parseFloat(stackStyle.borderTopWidth) || 0)) + 'px';
    hoverOverlay.style.right = 'auto'; hoverOverlay.style.bottom = 'auto';
    hoverOverlay.style.width = graphRect.width + 'px'; hoverOverlay.style.height = graphRect.height + 'px';
    hoverWidth = Math.max(1, Math.round(graphRect.width * dpr));
    hoverHeight = Math.max(1, Math.round(graphRect.height * dpr));
    hoverDpr = dpr;
    if (hoverOverlay.width !== hoverWidth || hoverOverlay.height !== hoverHeight) {
      hoverOverlay.width = hoverWidth; hoverOverlay.height = hoverHeight;
    }
    hoverOverlayDirty = true;
  };
  const drawHoverOverlay = () => {
    if (!hoverOverlayDirty) return;
    hoverOverlayDirty = false;
    const d = hoverDpr || devicePixelRatio || 1;
    const W = hoverWidth, H = hoverHeight;
    if (!W || !H) return;
    const c = hoverContext;
    c.clearRect(0, 0, W, H);
    if (hoverIndex == null || !graphSnapshot) return;
    const index = clamp(hoverIndex, 0, graphPoints - 1);
    const x = index / (graphPoints - 1) * W;
    const totalDb = graphSnapshot.interaction.totalDb[index];
    const bandDb = graphSnapshot.interaction.bandDb[selectedBand][index];
    const totalY = projectResponseY(totalDb, H);
    const bandY = projectResponseY(bandDb, H);
    c.save();
    c.strokeStyle = 'rgba(255,255,255,.52)'; c.lineWidth = d; c.setLineDash([3 * d, 4 * d]);
    c.beginPath(); c.moveTo(x, 0); c.lineTo(x, H); c.stroke(); c.setLineDash([]);
    c.fillStyle = 'rgba(255,255,255,.96)'; c.strokeStyle = 'rgba(255,255,255,.96)'; c.lineWidth = 1.5 * d;
    c.beginPath(); c.arc(x, totalY, 4.2 * d, 0, Math.PI * 2); c.fill(); c.stroke();
    if (Math.abs(bandY - totalY) > 5 * d) {
      c.fillStyle = hoverAccent;
      c.beginPath(); c.arc(x, bandY, 3.2 * d, 0, Math.PI * 2); c.fill(); c.stroke();
    }
    c.restore();
  };
  const meterUiCache = new WeakMap();
  const updateLevelMeters = () => {
    const now = performance.now();
    const update = (meter, value, meta, bar) => {
      const level = meter?.update(now);
      if (!level) return;
      const peakText = `Peak ${level.peakDb.toFixed(1)} dBFS`;
      const metaText = `RMS ${level.rmsDb.toFixed(1)} · L ${level.leftPeakDb.toFixed(1)} / R ${level.rightPeakDb.toFixed(1)} dBFS · True peak ≈ ${level.truePeakDb.toFixed(1)} dBTP · Hold ${level.peakHoldDb.toFixed(1)}`;
      const width = `${clamp((level.peakHoldDb + 60) / 60 * 100, 0, 100)}%`;
      if (value.textContent !== peakText) value.textContent = peakText;
      if (meta.textContent !== metaText) meta.textContent = metaText;
      if (bar.style.width !== width) bar.style.width = width;
      const risk = level.truePeakDb > -1, near = level.truePeakDb > -3 && level.truePeakDb <= -1;
      const previous = meterUiCache.get(bar) || {};
      if (previous.risk !== risk) bar.parentElement.classList.toggle('risk', risk);
      if (previous.near !== near) bar.parentElement.classList.toggle('near', near);
      meterUiCache.set(bar, { risk, near });
    };
    update(ctx.player.inputLevel, inputMeterValue, inputMeterMeta, inputMeterBar);
    update(ctx.player.outputLevel, outputMeterValue, outputMeterMeta, outputMeterBar);
  };
  let analyzerFrame = 0, lastMeterUpdate = 0;
  // Lightweight opt-in profiling, readable in DevTools with window.__eqPerf.snapshot().
  // Samples are bounded and no console output or per-frame DOM updates are performed.
  const eqPerfSamples = { raf: [], meterInterval: [], meters: [], graph: [], spectrum: [], pointer: [], hover: [] };
  let eqPerfLastRaf = 0, eqPerfPrevious = window.__eqPerf;
  const recordEqPerf = (key, value) => {
    const samples = eqPerfSamples[key]; samples.push(value);
    if (samples.length > 120) samples.shift();
  };
  const measureEqStage = (key, callback) => {
    const started = performance.now();
    try { return callback(); }
    finally { recordEqPerf(key, performance.now() - started); }
  };
  const eqPerfApi = {
    snapshot() {
      const summarize = (values) => {
        if (!values.length) return { avgMs:0, p95Ms:0, maxMs:0, samples:0 };
        const sorted = [...values].sort((a,b) => a-b);
        return { avgMs:Number((values.reduce((sum,v)=>sum+v,0)/values.length).toFixed(2)),
          p95Ms:Number(sorted[Math.min(sorted.length-1,Math.ceil(sorted.length*.95)-1)].toFixed(2)),
          maxMs:Number(sorted[sorted.length-1].toFixed(2)), samples:values.length };
      };
      const fps = (values) => values.length ? Number((1000/(values.reduce((sum,v)=>sum+v,0)/values.length)).toFixed(1)) : 0;
      return { rafFps:fps(eqPerfSamples.raf), meterFps:fps(eqPerfSamples.meterInterval),
        stages:Object.fromEntries(Object.entries(eqPerfSamples).filter(([key])=>!['raf','meterInterval'].includes(key)).map(([key,values])=>[key,summarize(values)])) };
    }
  };
  window.__eqPerf = eqPerfApi;
  const drawGraph = () => measureEqStage('graph', drawCurve);
  const graphResizeObserver = typeof ResizeObserver === 'function'
    ? new ResizeObserver(() => { refreshHoverOverlaySize(); requestAnimationFrame(drawGraph); }) : null;
  const handleGraphWindowResize = () => requestAnimationFrame(() => { refreshHoverOverlaySize(); drawGraph(); });
  window.addEventListener('resize', handleGraphWindowResize, { passive:true });
  window.visualViewport?.addEventListener('resize', handleGraphWindowResize, { passive:true });
  refreshHoverOverlaySize();
  graphResizeObserver?.observe(graphCanvasStack);
  graphResizeObserver?.observe(canvas);
  refreshSpectrumSize();
  const spectrumResizeObserver = typeof ResizeObserver === 'function'
    ? new ResizeObserver(() => refreshSpectrumSize()) : null;
  spectrumResizeObserver?.observe(spectrumOverlay);
  const spectrumThemeObserver = typeof MutationObserver === 'function'
    ? new MutationObserver(refreshSpectrumTheme) : null;
  spectrumThemeObserver?.observe(document.documentElement, { attributes:true, attributeFilter:['class','style'] });
  const animateAnalyzer = (timestamp = 0) => {
    if (!s.el.isConnected) return;
    if (eqPerfLastRaf) recordEqPerf('raf', timestamp - eqPerfLastRaf);
    eqPerfLastRaf = timestamp;
    if (timestamp - lastMeterUpdate >= 33) {
      if (lastMeterUpdate) recordEqPerf('meterInterval', timestamp - lastMeterUpdate);
      measureEqStage('meters', updateLevelMeters);
      lastMeterUpdate = timestamp;
    }
    measureEqStage('spectrum', drawSpectrumOverlay);
    if (pendingGraphPointer) measureEqStage('pointer', processGraphPointer);
    if (hoverOverlayDirty) measureEqStage('hover', drawHoverOverlay);
    analyzerFrame = requestAnimationFrame(animateAnalyzer);
  };
  const oc = s.close; s.close = () => {
    cancelAnimationFrame(analyzerFrame); graphResizeObserver?.disconnect(); spectrumResizeObserver?.disconnect(); spectrumThemeObserver?.disconnect();
    window.removeEventListener('resize', handleGraphWindowResize);
    window.visualViewport?.removeEventListener('resize', handleGraphWindowResize);
    un();
    if (window.__eqPerf === eqPerfApi) {
      if (eqPerfPrevious === undefined) delete window.__eqPerf;
      else window.__eqPerf = eqPerfPrevious;
    }
    oc();
  }; render(); analyzerFrame = requestAnimationFrame(animateAnalyzer);
}

// ======================= таймер сна =======================
export function sleepSheet(ctx) {
  const p = ctx.player; const s = sheet({ title: 'Таймер сна', size: 'sm' });
  const render = () => {
    const opt = (label, on, fn) => h('button.rowi.click', { onclick: () => { fn(); s.close(); } }, icon(on ? 'check-circle' : 'circle', 20), h('div.grow', label));
    s.setBody(h('div.group', [15, 30, 45, 60, 90].map((m) => opt(`${m} мин`, p.sleepTimerMinutes === m, () => p.setSleepTimer(m))),
      opt('После этого трека', p.sleepAfterTrack, () => p.sleepAfterCurrentTrack()),
      (p.sleepDeadline || p.sleepAfterTrack) ? h('button.rowi.click', { onclick: () => { p.setSleepTimer(null); p.sleepAfterTrack = false; p.emitState(); s.close(); } }, icon('x', 20), h('div.grow.red', 'Выключить таймер')) : null));
  }; render();
}

// ======================= очередь =======================
export function queueSheet(ctx) {
  const p = ctx.player; let dragFrom = null; let saving = false;
  const saveQueue = async () => {
    if (saving) return;
    const tracks = p.queue.slice(Math.max(0, p.position));
    if (!tracks.length) return toast('В очереди нет треков для сохранения.');
    const name = await promptDialog({ title: 'Сохранить очередь', message: `${tracks.length} треков будут добавлены в новый плейлист.`, value: 'Моя очередь', placeholder: 'Название плейлиста' });
    if (name == null || !name.trim()) return;
    saving = true;
    try {
      const id = ctx.lib.createLocal(name);
      let added = 0;
      // transferTracks prepends; walk backwards to preserve the visible queue order.
      for (let i = tracks.length - 1; i >= 0; i--) {
        const owner = ctx.lib.trackOwner(tracks[i].id);
        if (owner && owner.id !== id) added += await ctx.lib.transferTracks([tracks[i].id], owner.id, id, false);
      }
      if (!added) { await ctx.lib.deletePlaylist(id); toast('Не удалось сохранить треки очереди.'); return; }
      toast(`Сохранено треков: ${added}`, { title: 'Очередь сохранена' });
      ctx.nav.open(id);
      s.close();
    } catch (error) { toast(errText(error), { title: 'Не удалось сохранить очередь' }); }
    finally { saving = false; }
  };
  const s = sheet({ title: 'Очередь', size: 'lg', left: h('button.link.danger', { onclick: () => p.clearUpcoming() }, 'Очистить'), right: h('button.link', { onclick: saveQueue }, icon('music-list', 15), 'Сохранить') });
  const render = () => {
    if (!p.queue.length) return s.setBody(h('div.center-col.muted', 'Очередь пуста'));
    const list = h('div.vlist', { style: { padding: 0 } }, p.queue.map((t, i) => {
      const cur = i === p.position;
      const r = h('div.listrow' + (cur ? '.sel' : ''), { draggable: 'true', ondragstart: (e) => { dragFrom = i; e.dataTransfer.effectAllowed = 'move'; }, ondragover: (e) => { e.preventDefault(); r.style.boxShadow = '0 -2px 0 var(--a)'; }, ondragleave: () => { r.style.boxShadow = ''; },
        ondrop: (e) => { e.preventDefault(); if (dragFrom != null && dragFrom !== i) p.moveInQueue(dragFrom, i); dragFrom = null; }, onclick: () => p.jump(i) },
        h('span.grip', { style: { color: 'var(--text3)' } }, icon('grip', 16)), trackCover(t, 40, 8), h('div.grow', h('div.t' + (cur ? '.gtext' : ''), t.title), h('div.s', t.artist)),
        h('span.muted.tiny', formatTime(t.duration)), cur ? null : h('button.ibtn', { title: 'Убрать', onclick: (e) => { e.stopPropagation(); p.removeFromQueue(i); } }, icon('x', 15)));
      return r;
    }));
    s.setBody(list); const cur = list.children[p.position]; cur?.scrollIntoView({ block: 'center' });
  };
  const un = p.on('state', () => { if (!s.el.isConnected) return un(); if (!dragFrom) render(); }); render();
}

// ======================= плейлисты: правка / выбор =======================
export function editPlaylistSheet(ctx, id) {
  const p = ctx.lib.playlist(id); if (!p) return;
  const title = h('input.field', { value: p.title, placeholder: 'Название' }); const cov = h('div.pcover', { style: { width: '150px', margin: '0 auto' } });
  const upd = () => { const pl = ctx.lib.playlist(id); cov.replaceChildren(playlistCover(pl)); rm.classList.toggle('hidden', !pl.customCover); };
  const rm = h('button.btn.sm.danger', { onclick: async () => { await ctx.lib.removeCover(id); upd(); } }, icon('trash', 15), 'Убрать обложку');
  const s = sheet({ title: 'Изменить плейлист', left: h('button.link', { onclick: () => s.close() }, 'Отмена'), right: h('button.link', { onclick: () => { ctx.lib.renamePlaylist(id, title.value); s.close(); } }, 'Сохранить'),
    body: [cov, h('div', { style: { display: 'flex', gap: '8px', justifyContent: 'center' } }, h('button.btn.sm', { onclick: async () => { if (await ctx.lib.setCover(id)) upd(); } }, icon('image', 15), 'Выбрать обложку…'), rm), title] });
  upd(); title.addEventListener('keydown', (e) => { if (e.key === 'Enter') { ctx.lib.renamePlaylist(id, title.value); s.close(); } });
}
export function editTrackSheet(ctx, track, pid) {
  const t = h('input.field', { value: track.title, placeholder: 'Название' }), a = h('input.field', { value: track.artist, placeholder: 'Исполнитель' });
  const cover = h('div.track-artwork-preview', trackCover(track, 88, 14));
  const status = h('div.tiny.muted', track.customCoverPath ? 'Используется пользовательская обложка' : 'Используется исходная обложка трека');
  const pick = async () => { try { const changed = await ctx.lib.setTrackCover(track.id, pid); if (changed) { const current = ctx.lib.playlist(pid)?.tracks.find((x) => x.id === track.id); if (current) { cover.replaceChildren(trackCover(current, 88, 14)); status.textContent = 'Пользовательская обложка сохранена'; } } } catch (e) { toast(errText(e), { error: true, title: 'Не удалось изменить обложку' }); } };
  const reset = async () => { if (!await ctx.lib.resetTrackCover(track.id, pid)) return; const current = ctx.lib.playlist(pid)?.tracks.find((x) => x.id === track.id); if (current) cover.replaceChildren(trackCover(current, 88, 14)); status.textContent = 'Используется исходная обложка трека'; };
  const save = () => { ctx.lib.updateTrack(track.id, pid, t.value, a.value); s.close(); };
  const s = sheet({ title: 'Изменить трек', size: 'sm', left: h('button.link', { onclick: () => s.close() }, 'Отмена'), right: h('button.link', { onclick: save }, 'Сохранить'), body: [h('div.track-artwork-editor', cover, h('div.grow', status, h('div.row', h('button.btn.sm', { onclick: pick }, icon('image', 15), 'Изменить обложку'), track.customCoverPath ? h('button.btn.sm', { onclick: reset }, 'Сбросить') : null))), t, a] });
  [t, a].forEach((i) => i.addEventListener('keydown', (e) => e.key === 'Enter' && save()));
}
export function pickPlaylistSheet(ctx, { title = 'Выберите плейлист', exclude, onPick }) {
  const s = sheet({ title, size: 'sm', right: h('button.link', { onclick: () => s.close() }, 'Отмена') });
  const rows = ctx.lib.ordered.filter((p) => p.id !== exclude).map((p) => h('button.listrow', { onclick: () => { s.close(); onPick(p.id); } },
    h('div.pcover', { style: { width: '42px', borderRadius: '9px' } }, playlistCover(p)), h('div.grow', h('div.t', p.title), h('div.s', `${p.tracks.length} треков`))));
  s.setBody([h('button.listrow', { onclick: async () => { const n = await promptDialog({ title: 'Новый плейлист', placeholder: 'Название' }); if (n != null) { const id = ctx.lib.createLocal(n); s.close(); onPick(id); } } },
    h('span.ic', icon('plus-circle', 26)), h('div.grow', h('div.t', 'Новый плейлист'))), h('div.vlist', { style: { padding: 0 } }, rows)]);
}
export function managerSheet(ctx) {
  const s = sheet({ title: 'Управление плейлистами', size: 'lg' });
  const render = () => {
    const list = ctx.lib.ordered.filter((p) => p.id !== FAVORITES_ID);
    if (!list.length) return s.setBody(h('div.center-col.muted', 'Плейлистов пока нет'));
    s.setBody(h('div.vlist', { style: { padding: 0 } }, list.map((p, i) => h('div.listrow', h('div.pcover', { style: { width: '44px', borderRadius: '10px' } }, playlistCover(p)),
      h('div.grow', h('div.t', p.title), h('div.s', `${p.tracks.length} треков${p.isPinned ? ' · закреплён' : ''}`)),
      h('button.ibtn', { title: p.isPinned ? 'Открепить' : 'Закрепить', onclick: () => ctx.lib.setPinned(p.id, !p.isPinned) }, icon(p.isPinned ? 'pin-fill' : 'pin', 17)),
      h('button.ibtn', { title: 'Выше', disabled: i === 0, onclick: () => ctx.lib.movePlaylist(p.id, -1) }, icon('arrow-up', 17)),
      h('button.ibtn', { title: 'Ниже', disabled: i === list.length - 1, onclick: () => ctx.lib.movePlaylist(p.id, 1) }, icon('arrow-down', 17)),
      h('button.ibtn.danger', { title: 'Удалить', onclick: async () => { if (await confirmDialog({ title: `Удалить «${p.title}»?`, message: 'Плейлист и скачанные в него файлы будут удалены. Исходные локальные файлы не затрагиваются.', ok: 'Удалить', danger: true })) await ctx.lib.deletePlaylist(p.id); } }, icon('trash', 17))))));
  };
  const un = ctx.lib.on('change', () => { if (!s.el.isConnected) return un(); render(); }); render();
}

// ======================= привязка звука =======================
export function linkTrackSheet(ctx, pid, track) {
  const input = h('input.field', { placeholder: 'https://vk.ru/audio-2001_456…' }); const err = h('div.err');
  const link = async () => { if (!input.value.trim()) return; err.textContent = ''; ctx.lib.setBusy({ title: 'Привязываю трек…', fraction: null });
    try { await ctx.lib.linkVKTrack(track.id, pid, input.value.trim()); toast('Звук из VK привязан к треку.'); s.close(); } catch (e) { err.textContent = errText(e); } finally { ctx.lib.setBusy(null); } };
  const file = async () => { const r = await api().pickFiles(); if (!r.ok || !r.v.length) return; const m = await api().readMetadata([r.v[0]]); await ctx.lib.linkFile(track.id, pid, r.v[0], m.ok ? m.v[0] : null); toast('Файл привязан к треку.'); s.close(); };
  const q = encodeURIComponent(`${track.artist} ${track.title}`);
  const s = sheet({ title: 'Привязать звук', body: [h('div', h('div', { style: { fontWeight: 700 } }, track.title), h('div.muted', track.artist)),
    h('div.group', h('div.gh', 'Ссылка на трек VK'), h('div.vlist', input, err, h('div', { style: { display: 'flex', gap: '8px' } }, h('button.btn.sm', { onclick: () => api().openExternal(`https://vk.ru/audio?q=${q}`) }, icon('search', 15), 'Найти в VK'), h('button.btn.grad.sm', { style: { marginLeft: 'auto' }, onclick: link }, icon('link', 15), 'Привязать')))),
    h('div.group', h('button.rowi.click', { onclick: file }, icon('file-plus', 20), h('div.grow', h('div', 'Выбрать аудиофайл…'), h('div.tiny.muted', 'Файл останется на месте, приложение запомнит путь')))),
    h('div.help', { style: { padding: 0 } }, 'Так можно «оживить» трек Яндекс Музыки или Spotify, у которого нет своего источника звука.')] });
  input.addEventListener('keydown', (e) => e.key === 'Enter' && link());
}
