'use strict';
// Тесты main-процесса без Electron: медиасервер, VK-клиент (на мок-fetch), подпись Яндекса.
const Module = require('module'); const fs = require('fs'), os = require('os'), path = require('path'), http = require('http'), crypto = require('crypto');
const mem = {};
const mainSource = fs.readFileSync(path.join(__dirname, '..', 'main.js'), 'utf8');
if (!mainSource.includes("titleBarOverlay: { color: '#0a0a17', symbolColor: '#ffffff', height: 44 }")) throw new Error('Windows must use native Electron titleBarOverlay controls');
if (!mainSource.includes("handle('window:theme'") || !mainSource.includes('win.setTitleBarOverlay({ color, symbolColor:')) throw new Error('Windows native titlebar must accept validated theme colors');
const orig = Module._load;
Module._load = function (req, ...a) { if (req === 'electron') return { app: { getPath: () => os.tmpdir() }, net: { fetch: (...args) => global.fetch(...args) }, safeStorage: { isEncryptionAvailable: () => false } }; return orig.call(this, req, ...a); };
const { MediaServer } = require('../main/media-server'); const { VKClient, decodeHTML } = require('../main/vk'); const yandex = require('../main/yandex');
let failed = 0; const ok = (c, m) => { if (!c) { failed++; console.error('  ✗', m); } else console.log('  ✓', m); };
const get = (url, headers = {}) => new Promise((res, rej) => http.get(url, { headers }, (r) => { const c = []; r.on('data', (d) => c.push(d)); r.on('end', () => res({ status: r.statusCode, headers: r.headers, body: Buffer.concat(c) })); }).on('error', rej));

(async () => {
  console.log('Медиасервер');
  const f = path.join(os.tmpdir(), 'ms-test.bin'); const data = crypto.randomBytes(5000); fs.writeFileSync(f, data);
  const up = http.createServer((q, r) => { r.setHeader('X-Got-Ref', q.headers.referer || ''); const m = /bytes=(\d+)-(\d+)/.exec(q.headers.range || ''); if (m) { r.statusCode = 206; r.setHeader('Content-Range', `bytes ${m[1]}-${m[2]}/5000`); r.end(data.subarray(+m[1], +m[2] + 1)); } else r.end(data); }).listen(0, '127.0.0.1');
  await new Promise((r) => up.on('listening', r));
  const ms = new MediaServer(); await ms.start();
  let r = await get(ms.fileURL(f)); ok(r.status === 200 && r.body.equals(data), 'файл отдаётся целиком'); ok(r.headers['access-control-allow-origin'] === '*', 'CORS-заголовок для Web Audio');
  r = await get(ms.fileURL(f), { Range: 'bytes=100-199' }); ok(r.status === 206 && r.body.equals(data.subarray(100, 200)) && r.headers['content-range'] === 'bytes 100-199/5000', 'Range-запрос (перемотка)');
  r = await get(ms.fileURL(f).replace(ms.secret, 'wrong')); ok(r.status === 403, 'без секрета — 403');
  r = await get(ms.remoteURL(`http://127.0.0.1:${up.address().port}/x`, { Referer: 'https://vk.ru/' })); ok(r.status === 200 && r.body.equals(data) && r.headers['x-got-ref'] === undefined, 'прокси удалённого потока работает');
  r = await get(ms.remoteURL(`http://127.0.0.1:${up.address().port}/x`, { Referer: 'https://vk.ru/' }), { Range: 'bytes=10-19' }); ok(r.status === 206 && r.body.equals(data.subarray(10, 20)), 'прокси пробрасывает Range');
  ms.server.close(); up.close();

  console.log('VK-клиент (мок fetch)');
  const calls = []; const J = (o) => new Response(JSON.stringify(o), { status: 200, headers: { 'content-type': 'application/json' } });
  global.fetch = async (url, o = {}) => {
    calls.push(String(url));
    if (String(url).includes('get_anonym_token')) return J({ type: 'okay', data: { access_token: 'anonym.TEST', expired_at: Date.now() / 1000 + 3600 } });
    if (String(url).includes('audio.getPlaylistById')) return J({ response: { title: 'Мой микс', access_key: 'k', items: [
      { id: 1, owner_id: -5, artist: 'Zivert', title: 'Life', duration: 180, access_key: 'abc', photo_300: 'https://sun1.userapi.com/a.jpg' }, { id: 2, owner_id: -5, artist: '', title: 'bad', duration: 1 } ] } });
    return new Response('<html>', { status: 200 });
  };
  const vk = new VKClient(); const pl = await vk.fetchPlaylist({ owner: '-5', id: '9', key: 'k', url: 'https://vk.ru/music/playlist/-5_9' });
  ok(pl.title === 'Мой микс' && pl.tracks.length === 1, 'плейлист разобран, битые записи отброшены'); ok(pl.tracks[0].vkAudioId === '-5_1_abc' && pl.tracks[0].coverURL.includes('userapi.com'), 'id трека и обложка из доверенного CDN');
  ok(calls.some((c) => c.includes('get_anonym_token')), 'получен анонимный токен');
  ok(decodeHTML('A &amp; B &#39;x&#39; <b>t</b>&nbsp;') === "A & B 'x' t", 'декодирование HTML-сущностей VK');
  global.fetch = async (u) => (String(u).includes('get_anonym_token') ? J({ type: 'okay', data: { access_token: 'anonym.T', expired_at: 9e9 } }) : J({ error: { error_code: 15, error_msg: 'Access denied' } }));
  try { await new VKClient().fetchPlaylist({ owner: '-5', id: '9' }); ok(false, 'ожидалась ошибка доступа'); } catch (e) { ok(/публичный/.test(e.message), 'ошибка 15 → понятное сообщение про приватность'); }

  console.log('Яндекс: подпись прямой ссылки');
  const xml = '<download-info><host>h.example</host><path>/abc/def</path><ts>0001</ts><s>SS</s></download-info>';
  global.fetch = async (u) => (String(u).includes('/download-info') ? J({ result: [{ codec: 'mp3', bitrateInKbps: 192, downloadInfoUrl: 'https://i.example/di', preview: false }, { codec: 'mp3', bitrateInKbps: 320, downloadInfoUrl: 'https://i.example/di', preview: true }] }) : new Response(xml));
  yandex.creds.save('tok', null, null);
  const au = await yandex.audioURL('123'); const sig = crypto.createHash('md5').update('XGRlBW9FXlekgbPrRHuSi' + 'abc/def' + 'SS').digest('hex');
  ok(au.url === `https://h.example/get-mp3/${sig}/0001/abc/def`, 'URL get-mp3 с верной md5-подписью, preview отброшен');
  console.log(failed ? `\nПровалено: ${failed}` : '\nВсе тесты main-процесса пройдены'); process.exit(failed ? 1 : 0);
})().catch((e) => { console.error(e); process.exit(1); });
