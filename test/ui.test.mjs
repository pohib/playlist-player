// Дымовой UI-тест в headless Chromium с моком window.api (Electron для него не нужен).
import { createRequire } from 'module';
import http from 'http'; import fs from 'fs'; import path from 'path'; import { fileURLToPath } from 'url';
import { ACCENT_VARIANTS, APPEARANCES } from '../renderer/js/prefs.js';
let chromium; try { chromium = createRequire(import.meta.url)('playwright').chromium; } catch { chromium = createRequire('/opt/npm-tools/node_modules/')('playwright').chromium; }
const root = path.dirname(fileURLToPath(import.meta.url)); const shots = process.env.SHOTS || '/tmp/shots'; fs.mkdirSync(shots, { recursive: true });

// Self-contained deterministic audio fixtures; CI must not depend on files left
// behind by a developer machine or another test job.
fs.mkdirSync('/tmp/media', { recursive: true });
function writeWave(file, frequency) {
  const sampleRate = 16000, seconds = 40, samples = sampleRate * seconds, dataBytes = samples * 2;
  const wav = Buffer.alloc(44 + dataBytes);
  wav.write('RIFF', 0); wav.writeUInt32LE(36 + dataBytes, 4); wav.write('WAVE', 8);
  wav.write('fmt ', 12); wav.writeUInt32LE(16, 16); wav.writeUInt16LE(1, 20);
  wav.writeUInt16LE(1, 22); wav.writeUInt32LE(sampleRate, 24); wav.writeUInt32LE(sampleRate * 2, 28);
  wav.writeUInt16LE(2, 32); wav.writeUInt16LE(16, 34); wav.write('data', 36); wav.writeUInt32LE(dataBytes, 40);
  for (let i = 0; i < samples; i++) wav.writeInt16LE(Math.round(Math.sin(2 * Math.PI * frequency * i / sampleRate) * 9000), 44 + i * 2);
  fs.writeFileSync(file, wav);
}
writeWave('/tmp/media/a.wav', 440); writeWave('/tmp/media/b.wav', 660);

const media = http.createServer((q, r) => { const f = '/tmp/media/' + path.basename(q.url); r.setHeader('Access-Control-Allow-Origin', '*'); if (!fs.existsSync(f)) { r.statusCode = 404; return r.end(); }
  const s = fs.statSync(f); const m = /bytes=(\d+)-(\d*)/.exec(q.headers.range || ''); r.setHeader('Accept-Ranges', 'bytes'); r.setHeader('Content-Type', 'audio/wav');
  if (m) { const a = +m[1], b = m[2] ? +m[2] : s.size - 1; r.statusCode = 206; r.setHeader('Content-Range', `bytes ${a}-${b}/${s.size}`); r.setHeader('Content-Length', b - a + 1); fs.createReadStream(f, { start: a, end: b }).pipe(r); }
  else { r.setHeader('Content-Length', s.size); fs.createReadStream(f).pipe(r); } }).listen(0, '127.0.0.1');
await new Promise((r) => media.on('listening', r)); const mport = media.address().port;

const visualCaptureOnly = process.env.VISUAL_CAPTURE_ONLY === '1';
const errors = []; let failed = 0;
const ok = (condition, message) => {
  if (visualCaptureOnly) { console.log('  · capture-only:', message); return; }
  if (!condition) { failed++; console.error('  ✗', message); }
  else console.log('  ✓', message);
};

// Reference screenshots cover every primary UI state under every shipped accent.
// CSS tokens are set directly so each state can be captured without changing
// the persisted user preference or rebuilding the mock library between themes.
const accentThemes = {
  default: { a: [255, 77, 143], b: [120, 97, 255] },
  pink: { a: [255, 61, 140], b: [194, 64, 219] },
  violet: { a: [158, 92, 255], b: [89, 79, 235] },
  blue: { a: [56, 148, 255], b: [56, 209, 235] },
  mint: { a: [51, 209, 168], b: [61, 168, 240] },
};
const screenshotManifest = { source: 'pc-port', viewport: { width: 1240, height: 820 }, appearances: Object.keys(APPEARANCES), themes: Object.keys(accentThemes), states: [], files: [], appearanceStates: [], appearanceFiles: [] };
async function captureAppearanceMatrix(state) {
  screenshotManifest.appearanceStates.push(state);
  for (const [appearance, accents] of Object.entries(ACCENT_VARIANTS)) {
    for (const [accent, colors] of Object.entries(accents)) {
      if (state === '08-settings') {
        await page.locator('.sheet .appearance-swatch').nth(Object.keys(APPEARANCES).indexOf(appearance)).click();
        await page.locator('.sheet .swatches .sw').nth(Object.keys(accents).indexOf(accent)).click();
      } else {
        await page.evaluate(async ({ appearance, accent }) => {
          const { prefs } = await import('./js/prefs.js');
          prefs.set('app.appearanceTheme', appearance);
          prefs.set('app.accentTheme', accent);
        }, { appearance, accent });
      }
      const file = state + '-' + appearance + '-' + accent + '.png';
      await page.screenshot({ path: path.join(shots, file), animations: 'disabled' });
      screenshotManifest.appearanceFiles.push(file);
    }
  }
}
async function captureThemeMatrix(state) {
  screenshotManifest.states.push(state);
  for (const [theme, colors] of Object.entries(accentThemes)) {
    await page.evaluate(({ a, b }) => {
      const style = document.documentElement.style;
      style.setProperty('--a-rgb', a.join(',')); style.setProperty('--b-rgb', b.join(','));
      style.setProperty('--a', 'rgb(' + a.join(' ') + ')'); style.setProperty('--b', 'rgb(' + b.join(' ') + ')');
    }, colors);
    if (state === '08-settings') {
      await page.locator('.sheet .swatches .sw').nth(Object.keys(accentThemes).indexOf(theme)).click();
      await page.waitForTimeout(80);
    }
    const file = state + '-' + theme + '.png';
    await page.screenshot({ path: path.join(shots, file), animations: 'disabled' });
    screenshotManifest.files.push(file);
  }
  if (state === '08-settings') {
    await page.locator('.sheet .swatches .sw').first().click();
    await page.waitForTimeout(80);
  }
  const base = accentThemes.default;
  await page.evaluate(({ a, b }) => {
    const style = document.documentElement.style;
    style.setProperty('--a-rgb', a.join(',')); style.setProperty('--b-rgb', b.join(','));
    style.setProperty('--a', 'rgb(' + a.join(' ') + ')'); style.setProperty('--b', 'rgb(' + b.join(' ') + ')');
  }, base);
}

const browser = await chromium.launch({ args: ['--allow-file-access-from-files', '--autoplay-policy=no-user-gesture-required', '--disable-web-security'] });
const page = await browser.newPage({ viewport: { width: 1240, height: 820 } });
page.on('pageerror', (e) => errors.push('pageerror: ' + e.message)); page.on('console', (m) => { if (m.type() === 'error') errors.push('console: ' + m.text()); });

await page.addInitScript((mport) => {
  localStorage.setItem('app.spectrum.playlist.enabled', 'true');
  localStorage.setItem('app.spectrum.mini.enabled', 'true');
  const kv = {}; const ok = (v) => Promise.resolve({ ok: true, v }); const fail = (e) => Promise.resolve({ ok: false, error: e });
  const mk = (i, src) => ({ source: src, artist: ['Zivert', 'Басты', 'Anna Asti', 'Мот'][i % 4], title: `Трек номер ${i + 1}`, duration: 200 + i, vkAudioId: src === 'vk' ? `-1_${i}_aa_bb` : undefined, ymId: src === 'yandex' ? String(i) : undefined });
  window.__calls = []; const failedOnce = new Set([3, 7]);
  window.api = { platform: 'win32',
    kv: { get: (k) => ok(kv[k] ?? null), set: (k, v) => { kv[k] = JSON.parse(JSON.stringify(v)); return ok(true); } },
    vk: { fetchPlaylist: (r) => { window.__calls.push(['vk.pl', r]); return ok({ title: 'Тестовый VK', tracks: Array.from({ length: 12 }, (_, i) => mk(i, 'vk')) }); }, fetchProfile: () => fail('нет доступа'), fetchTrack: () => ok({ ...mk(99, 'vk'), addedManually: true }), expandShort: (u) => ok(u) },
    ym: { status: () => ok({ connected: false }), login: () => new Promise(() => {}), cancelLogin: () => ok(1), logout: () => ok(1), accountPlaylists: () => fail('нет входа'),
      fetchPlaylist: () => ok({ title: 'Яндекс мок', tracks: [mk(0, 'yandex'), mk(1, 'yandex')] }), fetchTrack: () => ok(mk(5, 'yandex')) },
    sp: { status: () => ok({ connected: false, clientId: '', redirect: 'http://127.0.0.1:8888/callback' }), setClientId: () => ok(1), login: () => fail('x'), logout: () => ok(1), accountPlaylists: () => ok([]), fetchPlaylist: () => ok([]), savedTracks: () => ok([]) },
    updates: { status: () => ok({ ready: false }), check: () => ok({ hasUpdate: false, latestVersion: '1.7.0' }), download: () => ok(1), install: () => ok(1) },
    resolve: (t) => ok({ url: `http://127.0.0.1:${mport}/${(+(t.vkAudioId || '0_0').split('_')[1] || 0) % 2 ? 'b' : 'a'}.wav` }),
    download: ({ track }) => new Promise((resolve) => setTimeout(() => { const index = +(track.vkAudioId || '').split('_')[1]; if (failedOnce.has(index)) { failedOnce.delete(index); resolve({ ok: false, error: 'Сервер временно недоступен' }); } else resolve({ ok: true, v: { path: '/tmp/fake/' + track.id + '.mp3' } }); }, 60)), cancelDownload: () => ok(1), removeFiles: () => ok(1),
    pickFiles: () => ok([]), pickFolders: () => ok([]), pickImage: () => ok(null), scanFolder: () => ok([]), readMetadata: (p) => ok(p.map((x) => ({ path: x, title: x, artist: 'A', duration: 10 }))),
    fileURL: () => ok('http://127.0.0.1:1/f/s/'), fileExists: () => ok(true), isDir: () => ok(false), pathForFile: () => '', transferFile: () => ok('/tmp/x.mp3'), removePlaylistDir: () => ok(1),
    openExternal: () => ok(1), readClipboard: () => ok('https://vk.ru/music/playlist/-1_77_abcd1234'), writeClipboard: () => ok(1), setKeepAwake: () => ok(1), appInfo: () => ok({ version: '1.5.4', dataPath: '/tmp/data', platform: 'win32' }),
    on: () => () => {} };
}, mport);

await page.goto('file://' + path.join(root, '../renderer/index.html')); await page.waitForSelector('.topbar');
console.log('Пустое состояние'); ok(await page.locator('.empty h2').count() === 1, 'экран приветствия показан'); await page.screenshot({ path: shots + '/01-empty.png' }); await captureThemeMatrix('01-empty');

console.log('Импорт по ссылке (Ctrl+L)'); await page.keyboard.press('Control+l'); await page.waitForSelector('.sheet textarea'); ok((await page.inputValue('.sheet textarea')).includes('vk.ru'), 'ссылка подставлена из буфера');
await page.click('.sheet .btn.grad'); await page.waitForSelector('.pl-head h1'); ok(await page.textContent('.pl-head h1') === 'Тестовый VK', 'открылся импортированный плейлист'); ok(await page.locator('.trow').count() === 12, '12 треков в списке'); ok(await page.locator('.trow canvas.spec').count() === 0, 'спектр не создаётся в строках, пока нет текущего трека'); ok(await page.evaluate(() => getComputedStyle(document.querySelector('.pl-head')).display) === 'grid', 'шапка плейлиста использует адаптивную двухколоночную сетку');
await page.waitForTimeout(400); await page.screenshot({ path: shots + '/02-playlist.png' }); await captureThemeMatrix('02-playlist');

console.log('Воспроизведение'); await page.locator('.trow').nth(2).click(); await page.waitForSelector('.mini', { timeout: 5000 });
await page.waitForFunction(() => window.__app.player.isPlaying && window.__app.player.audio.currentTime > 0.3, null, { timeout: 8000 }); ok(true, 'трек играет, время идёт');
ok(await page.locator('.trow.cur.pl').count() === 1, 'играющий трек подсвечен'); ok(await page.locator('.trow.cur canvas.spec').count() === 1 && await page.locator('.trow:not(.cur) canvas.spec').count() === 0, 'спектр присутствует только фоном у текущего трека'); ok(await page.evaluate(() => !!window.__app.player.ctx && window.__app.player.spectrum.analyser != null), 'Web Audio: эквалайзер и анализатор подключены'); ok(await page.locator('.mini .vol input').evaluate((el) => el.style.background.includes('linear-gradient')), 'у громкости есть цветная заполненная часть');
await page.screenshot({ path: shots + '/03-mini.png' }); await captureThemeMatrix('03-mini-player');
await page.keyboard.press('Space'); await page.waitForTimeout(200); ok(!(await page.evaluate(() => window.__app.player.isPlaying)), 'Пробел ставит на паузу'); await page.keyboard.press('Space'); await page.waitForTimeout(300);
await page.click('.mini .transport-center button[title="Следующий"]'); await page.waitForFunction(() => window.__app.player.position === 3); ok(true, '«Следующий» переключает трек');

console.log('Полный плеер'); await page.click('.mini .info'); await page.waitForSelector('.full'); await page.waitForTimeout(700); ok(await page.locator('.full h2').textContent() === 'Трек номер 4', 'название в полном плеере');
await page.waitForTimeout(600); const lvl = await page.evaluate(() => Math.max(...window.__app.player.spectrum.bars)); ok(lvl > 0.05, `спектр реагирует на звук (макс. полоса ${lvl.toFixed(2)})`);
await page.screenshot({ path: shots + '/04-full.png' }); await captureThemeMatrix('04-full-player');
const box = await page.locator('.full .seek').boundingBox(); await page.mouse.click(box.x + box.width * 0.5, box.y + box.height / 2); await page.waitForTimeout(300); const ct = await page.evaluate(() => window.__app.player.audio.currentTime); ok(ct > 15 && ct < 25, `перемотка кликом по полосе (${ct.toFixed(1)} c)`);
ok(await page.locator('.full .volrow input').evaluate((el) => el.style.background.includes('linear-gradient')), 'у громкости полного плеера есть заполненная часть'); await page.click('.full .tools .chip:last-child'); await page.waitForSelector('.eqcurve'); await page.waitForSelector('.eq-spectrum-overlay', { state: 'attached' }); await page.waitForTimeout(300); ok(await page.locator('.eq-spectrum-overlay').count() === 1, 'анализатор реального времени отображается в эквалайзере'); await page.screenshot({ path: shots + '/05-eq.png' }); await captureThemeMatrix('05-equalizer');
const gbefore = await page.evaluate(() => window.__app.player.eq.gains[0]); const gainInput = page.locator('.band-number.band-gain').first(); await gainInput.fill('8.0'); await gainInput.press('Enter'); ok((await page.evaluate(() => window.__app.player.eq.gains[0])) > gbefore + 4, 'числовой регулятор эквалайзера меняет усиление');
await page.click('.presets .chip:nth-child(2)'); ok((await page.evaluate(() => window.__app.player.eq.presetName)) === 'Бас', 'пресет «Бас» применяется'); await page.keyboard.press('Escape'); await page.keyboard.press('Escape'); await page.waitForTimeout(400); ok(await page.locator('.full').count() === 0, 'Esc закрывает окна');

console.log('Библиотека'); await page.keyboard.press('Escape'); await page.waitForSelector('.grid'); ok(await page.locator('.pcard').count() === 1, 'карточка плейлиста на главной'); await page.screenshot({ path: shots + '/06-home.png' }); await captureThemeMatrix('06-library-home');
await page.fill('.topbar .search input', 'номер 7'); await page.waitForSelector('.trow'); ok(await page.locator('.trow').count() === 1, 'глобальный поиск находит трек'); await page.fill('.topbar .search input', ''); await page.waitForSelector('.grid');
await page.click('.top-actions .ibtn.glass'); await page.waitForSelector('.menu'); await page.waitForTimeout(300); await page.screenshot({ path: shots + '/07-menu.png' }); await captureThemeMatrix('07-add-menu'); await page.keyboard.press('Escape'); await page.mouse.click(5, 400);
await page.click('button[title="Настройки"]'); await page.waitForSelector('.sheet .swatches'); await page.waitForTimeout(450); await page.screenshot({ path: shots + '/08-settings.png' }); await captureThemeMatrix('08-settings'); await captureAppearanceMatrix('08-settings'); await page.locator('.sheet .appearance-swatch').first().click(); await page.locator('.sheet .swatches .sw').nth(3).click(); await page.click('.sheet .swatches .sw:nth-child(4)'); ok((await page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue('--a-rgb'))).includes('56') && await page.evaluate(() => JSON.parse(localStorage.getItem('app.accentTheme')) === 'blue'), 'смена акцентной темы сохраняется в настройках'); await page.keyboard.press('Escape');
console.log('Очередь воспроизведения'); await page.locator('.mini button[title="Очередь"]').click(); await page.waitForSelector('.sheet .listrow'); ok(await page.locator('.sheet .listrow').count() >= 2, 'очередь отображает текущий и следующие треки'); await page.screenshot({ path: shots + '/12-queue.png' }); await captureAppearanceMatrix('12-queue'); await page.keyboard.press('Escape');

console.log('Офлайн-загрузка и режим правки'); await page.click('.pcard'); await page.waitForSelector('.dlpanel'); await page.click('.dlpanel .btn.dashed'); await page.waitForSelector('.dlpanel .dl-failures'); await page.waitForFunction(() => document.querySelectorAll('.dlpanel .dl-failure').length === 2, null, { timeout: 8000 }); ok(await page.locator('.dlpanel .dl-failure').count() === 2, 'панель перечисляет оба трека с ошибкой загрузки'); ok((await page.locator('.dlpanel .dl-failure-reason').first().textContent()).includes('Сервер временно недоступен'), 'для неудачной загрузки показана причина'); ok(await page.locator('.dlpanel .dl-failure-name').count() === 2 && await page.locator('.dlpanel .dl-failure-artist').count() === 2, 'для каждого сбоя показаны название и исполнитель'); await page.screenshot({ path: shots + '/10-offline-panel-failed.png' }); await page.click('.dlpanel .dl-retry'); await page.waitForFunction(() => window.__app.lib.playlists[0].tracks.every((t) => t.localPath), null, { timeout: 8000 }); ok(true, 'повторная загрузка только неудачных треков завершилась'); await page.waitForTimeout(300); ok((await page.locator('.dlpanel .dl-complete').textContent()).includes('Всё скачано'), 'панель показывает «Всё скачано» после повтора'); await page.screenshot({ path: shots + '/10-offline-panel.png' }); await captureThemeMatrix('10-offline-panel');
await page.click('button[title="Режим правки"]'); await page.locator('.trow').nth(0).click(); await page.waitForTimeout(150); await page.locator('.trow').nth(1).click(); await page.waitForTimeout(150); ok(await page.locator('.editbar .cnt b').textContent() === '2', 'выбор треков в режиме правки'); await page.screenshot({ path: shots + '/09-edit.png' }); await captureThemeMatrix('09-playlist-edit');
await page.click('.editbar .eb.danger'); await page.waitForSelector('.sheet .btn.danger'); await page.click('.sheet .btn.danger'); await page.waitForTimeout(300); ok(await page.locator('.trow').count() === 10, 'удаление выбранных треков');

console.log('Контекстное меню трека'); await page.click('button[title="Готово"]'); await page.waitForTimeout(150); await page.locator('.trow').nth(1).click({ button: 'right' }); await page.waitForSelector('.menu'); ok(await page.locator('.menu .mi').count() >= 8, 'меню трека открыто'); await page.screenshot({ path: shots + '/11-trackmenu.png' }); await captureThemeMatrix('11-track-context-menu'); await page.keyboard.press('Escape');

if (!visualCaptureOnly) { console.log('Консоль браузера'); ok(errors.length === 0, 'нет ошибок JS (' + errors.join(' | ') + ')'); }
fs.writeFileSync(path.join(shots, 'manifest.json'), JSON.stringify(screenshotManifest, null, 2));
const gallery = ['<!doctype html><meta charset="utf-8"><title>Electron UI reference</title>', '<style>body{margin:24px;background:#111;color:#eee;font:14px system-ui}h1{font-size:22px}h2{margin-top:32px}section{display:grid;grid-template-columns:repeat(auto-fill,minmax(320px,1fr));gap:16px}figure{margin:0;padding:8px;background:#222;border-radius:8px}img{display:block;width:100%;height:auto}figcaption{padding:8px 2px;color:#ccc}</style>', '<h1>Playlist Player — Electron UI reference</h1>', ...screenshotManifest.states.map((state) => '<h2>' + state + '</h2><section>' + Object.keys(accentThemes).map((theme) => '<figure><img loading="lazy" src="' + state + '-' + theme + '.png"><figcaption>Classic · ' + theme + '</figcaption></figure>').join('') + '</section>'), ...screenshotManifest.appearanceStates.map((state) => '<h2>' + state + ' · appearance × accent</h2><section>' + screenshotManifest.appearanceFiles.filter((file) => file.startsWith(state + '-')).map((file) => '<figure><img loading="lazy" src="' + file + '"><figcaption>' + file.replace(state + '-', '').replace('.png', '') + '</figcaption></figure>').join('') + '</section>')].join('\n');
fs.writeFileSync(path.join(shots, 'index.html'), gallery);
await browser.close(); media.close(); console.log(`\nСнимков состояний: ${screenshotManifest.states.length}; тем: ${screenshotManifest.themes.length}; файлов: ${screenshotManifest.files.length}`); console.log(failed ? `\nПровалено: ${failed}` : '\nВсе UI-проверки пройдены'); process.exit(failed ? 1 : 0);
