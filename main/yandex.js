'use strict';
// Порт YandexClient / YandexOAuthLogin (Device Flow). API неофициальный.
const crypto = require('crypto');
const { net } = require('electron');
const secrets = require('./secrets');
const { AppError, formEncode, sleep, str } = require('./util');
const fetchY = (url, options = {}) => net.fetch(url, { ...options, redirect: 'follow' });

const CLIENT_ID = '23cabbbdc6cd418abb4b39c32c41195d';
const CLIENT_SECRET = '53bc75238f0c4d08' + 'a118e51fe9203300';
const BASE = 'https://api.music.yandex.net';
const OAUTH = 'https://oauth.yandex.ru';
const SIGN_SALT = 'XGRlBW9FXlekgbPrRHuSi';

const creds = {
  get token() { return secrets.get('ym.token'); },
  get refresh() { return secrets.get('ym.refresh'); },
  get expiresAt() { return parseFloat(secrets.get('ym.exp') || '0') || 0; },
  save(access, refresh, expiresIn) {
    secrets.set('ym.token', access);
    if (refresh) secrets.set('ym.refresh', refresh);
    if (expiresIn) secrets.set('ym.exp', String(Date.now() / 1000 + expiresIn));
  },
  clear() { ['ym.token', 'ym.refresh', 'ym.exp'].forEach((k) => secrets.set(k, null)); },
};

let loginCtl = null;

async function oauthPost(p, fields) {
  let last;
  for (let a = 0; a < 6; a++) {
    if (loginCtl?.cancelled) throw new AppError('Вход отменён.');
    try {
      const r = await fetchY(`${OAUTH}/${p}`, { method: 'POST', headers: { 'Content-Type': 'application/x-www-form-urlencoded', Accept: 'application/json' }, body: formEncode(fields) });
      return { status: r.status, json: await r.json().catch(() => ({})) };
    } catch (e) { last = e; await sleep(Math.min(2 ** a, 12) * 1000); }
  }
  throw last || new AppError('Не удалось связаться с Яндекс OAuth.');
}

async function signIn(onCode) {
  loginCtl = { cancelled: false };
  const ctl = loginCtl;
  const deviceId = crypto.randomUUID().replace(/-/g, '').slice(0, 10);
  const { status, json: c } = await oauthPost('device/code', { client_id: CLIENT_ID, device_id: deviceId, device_name: 'PlaylistPlayer Desktop' });
  const verification = c.verification_url_complete || c.verification_url;
  if (status >= 300 || !c.device_code || !c.user_code || !verification)
    throw new AppError(c.error_description || c.error || 'Не удалось получить код входа Яндекс Музыки.');
  onCode(c.user_code, verification);
  let interval = Math.max(c.interval || 5, 2);
  const deadline = Date.now() + Math.max(c.expires_in || 0, 30) * 1000;
  while (Date.now() < deadline) {
    await sleep(interval * 1000);
    if (ctl.cancelled) throw new AppError('Вход отменён.');
    const { status: s, json: p } = await oauthPost('token', { grant_type: 'device_code', code: c.device_code, client_id: CLIENT_ID, client_secret: CLIENT_SECRET });
    if (s >= 200 && s < 300 && p.access_token) { creds.save(p.access_token, p.refresh_token, p.expires_in); return true; }
    if (p.error === 'authorization_pending') continue;
    if (p.error === 'slow_down') { interval += 5; continue; }
    throw new AppError(p.error_description || p.error || 'Яндекс не подтвердил авторизацию.');
  }
  throw new AppError('Время действия кода входа истекло. Попробуй войти ещё раз.');
}
const cancelLogin = () => { if (loginCtl) loginCtl.cancelled = true; };

async function refreshIfNeeded() {
  if (!creds.token || !creds.refresh || !creds.expiresAt || creds.expiresAt - Date.now() / 1000 > 90) return;
  try {
    const r = await fetchY(`${OAUTH}/token`, { method: 'POST', headers: { 'Content-Type': 'application/x-www-form-urlencoded' },
      body: formEncode({ grant_type: 'refresh_token', refresh_token: creds.refresh, client_id: CLIENT_ID, client_secret: CLIENT_SECRET }) });
    if (r.status === 400) return creds.clear();
    const p = await r.json();
    if (r.ok && p.access_token) creds.save(p.access_token, p.refresh_token || creds.refresh, p.expires_in);
  } catch {}
}

async function request(p, { method = 'GET', form } = {}) {
  await refreshIfNeeded();
  const headers = { Accept: 'application/json', 'User-Agent': 'Yandex-Music-API', 'X-Yandex-Music-Client': 'YandexMusicAndroid/24023231' };
  if (creds.token) headers.Authorization = `OAuth ${creds.token}`;
  if (form) headers['Content-Type'] = 'application/x-www-form-urlencoded';
  let r;
  try { r = await fetchY(BASE + p, { method, headers, body: form ? formEncode(form) : undefined }); }
  catch { throw new AppError('Не удалось связаться с Яндекс Музыкой. Проверь соединение.'); }
  if (r.status === 401 || r.status === 403) throw new AppError('Яндекс не отдал данные без входа: плейлист приватный или доступ ограничен.');
  if (r.status === 404) throw new AppError('Плейлист или трек не найден. Проверь ссылку и что плейлист публичный.');
  if (!r.ok) throw new AppError(`Яндекс Музыка вернула ошибку ${r.status}.`);
  const obj = await r.json().catch(() => null);
  if (!obj || obj.result === undefined) throw new AppError('Яндекс Музыка вернула ответ неизвестного формата.');
  return obj.result;
}

const coverURL = (u) => { if (!u) return null; let s = u.replace(/%%/g, '400x400'); if (!s.startsWith('http')) s = 'https://' + s; return s; };

function makeTrack(d) {
  const id = str(d.id); if (!id) return null;
  let title = str(d.title).trim(); if (!title) return null;
  if (d.version) title += ` (${d.version})`;
  const artists = (d.artists || []).map((a) => a.name).filter(Boolean);
  const album = d.albums?.[0]; const albumId = album ? str(album.id) : '';
  return { source: 'yandex', artist: artists.length ? artists.join(', ') : 'Неизвестный исполнитель', title,
    duration: Math.max(0, Math.floor((d.durationMs || 0) / 1000)),
    coverURL: coverURL(d.coverUri) || coverURL(album?.coverUri) || coverURL(d.ogImage),
    ymId: id, ymURL: albumId ? `https://music.yandex.ru/album/${albumId}/track/${id}` : `https://music.yandex.ru/track/${id}` };
}

async function fetchAccountPlaylists() {
  if (!creds.token) throw new AppError('Сначала подключи аккаунт Яндекс Музыки в настройках.');
  const st = await request('/account/status');
  const uid = str(st?.account?.uid);
  if (!uid) throw new AppError('Не удалось определить пользователя Яндекс Музыки. Переподключи аккаунт.');
  const raw = await request(`/users/${uid}/playlists/list`);
  if (!Array.isArray(raw)) throw new AppError('Яндекс Музыка вернула список плейлистов в неизвестном формате.');
  const out = raw.map((it) => {
    const kind = str(it.kind); if (!kind) return null;
    const owner = str(it.uid) || uid; const title = str(it.title).trim();
    return { id: `${owner}:${kind}`, title: title ? title.slice(0, 120) : 'Плейлист', url: `https://music.yandex.ru/users/${owner}/playlists/${kind}`,
      trackCount: Math.max(0, it.trackCount ?? it.tracks?.length ?? 0), coverURL: coverURL(it.cover?.uri || it.coverUri) };
  }).filter(Boolean);
  if (!out.some((p) => p.id === `${uid}:3`)) {
    let n = 0;
    try { n = (await request(`/users/${uid}/likes/tracks`))?.library?.tracks?.length || 0; } catch {}
    out.push({ id: `${uid}:3`, title: 'Мне нравится', url: `https://music.yandex.ru/users/${uid}/playlists/3`, trackCount: n, coverURL: null });
  }
  return out.sort((a, b) => a.title.localeCompare(b.title, 'ru'));
}

async function fetchPlaylist(ref) {
  const path = ref.uuid ? `/playlist/${ref.uuid}` : `/users/${encodeURIComponent(ref.owner)}/playlists/${ref.kind}`;
  const result = await request(path);
  const items = result.tracks || [];
  const full = {}; const missing = [];
  for (const it of items) {
    const id = str(it.id) || str(it.track?.id); if (!id) continue;
    if (it.track) full[id] = it.track; else missing.push(it.albumId ? `${id}:${it.albumId}` : id);
  }
  for (let i = 0; i < missing.length; i += 100) {
    try { const list = await request('/tracks', { method: 'POST', form: { 'track-ids': missing.slice(i, i + 100).join(',') } });
      for (const t of list) if (t.id != null) full[str(t.id)] = t; } catch {}
  }
  const tracks = items.map((it) => { const d = full[str(it.id) || str(it.track?.id)]; return d && makeTrack(d); }).filter(Boolean);
  if (!tracks.length) throw new AppError('Яндекс Музыка не вернула треков. Возможно, плейлист пуст или приватный.');
  const t = str(result.title).trim();
  return { title: t ? t.slice(0, 120) : 'Плейлист Яндекс Музыки', tracks };
}

async function fetchTrack({ id, albumId }) {
  const list = await request('/tracks', { method: 'POST', form: { 'track-ids': albumId ? `${id}:${albumId}` : id } });
  const t = Array.isArray(list) && list[0] && makeTrack(list[0]);
  if (!t) throw new AppError('Яндекс Музыка не вернула трек.');
  t.addedManually = true; return t;
}

/** Возвращает { url, headers } прямой ссылки на аудио. */
async function audioURL(ymId) {
  if (!ymId) throw new AppError('У трека нет ID Яндекс Музыки.');
  if (!creds.token) throw new AppError('Для воспроизведения треков Яндекс Музыки войди через Яндекс ID в настройках приложения.');
  const info = await request(`/tracks/${ymId}/download-info`);
  const v = (Array.isArray(info) ? info : []).filter((x) => x.preview !== true && String(x.codec).toLowerCase() === 'mp3')
    .sort((a, b) => (b.bitrateInKbps || 0) - (a.bitrateInKbps || 0))[0];
  if (!v?.downloadInfoUrl) throw new AppError('Яндекс не предоставил полный аудиопоток. Проверь подписку и доступ к треку.');
  const headers = { 'User-Agent': 'Yandex-Music-API' };
  if (v.downloadInfoUrl.toLowerCase().includes('.m3u8')) return { url: v.downloadInfoUrl, headers, hls: true };
  const r = await fetchY(v.downloadInfoUrl, { headers });
  if (!r.ok) throw new AppError('Не удалось получить аудиопоток Яндекс Музыки.');
  const xml = await r.text();
  const tag = (n) => new RegExp(`<${n}>([^<]*)</${n}>`).exec(xml)?.[1];
  const host = tag('host'), p = tag('path'), ts = tag('ts'), s = tag('s');
  if (!host || !p || !ts || !s) throw new AppError('Яндекс вернул неподдерживаемый формат аудиопотока.');
  const sig = crypto.createHash('md5').update(SIGN_SALT + p.slice(1) + s).digest('hex');
  return { url: `https://${host}/get-mp3/${sig}/${ts}${p}`, headers };
}

module.exports = { signIn, cancelLogin, creds, fetchAccountPlaylists, fetchPlaylist, fetchTrack, audioURL };
