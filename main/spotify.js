'use strict';
// Spotify: OAuth 2.0 Authorization Code + PKCE, loopback redirect (http://127.0.0.1:8888/callback).
const http = require('http');
const crypto = require('crypto');
const secrets = require('./secrets');
const { AppError, formEncode, fetchT } = require('./util');

const REDIRECT = 'http://127.0.0.1:8888/callback';
const SCOPE = 'playlist-read-private playlist-read-collaborative user-library-read user-read-private';
const b64u = (b) => Buffer.from(b).toString('base64url');

const creds = {
  get access() { return secrets.get('sp.access'); },
  get refresh() { return secrets.get('sp.refresh'); },
  get exp() { return parseFloat(secrets.get('sp.exp') || '0') || 0; },
  get clientId() { return secrets.get('sp.client') || ''; },
  set clientId(v) { secrets.set('sp.client', (v || '').trim()); },
  save(a, r, e) { secrets.set('sp.access', a); if (r) secrets.set('sp.refresh', r); if (e) secrets.set('sp.exp', String(Date.now() / 1000 + e)); },
  clear() { ['sp.access', 'sp.refresh', 'sp.exp'].forEach((k) => secrets.set(k, null)); },
};
const errMsg = (j, fb) => j?.error_description || (typeof j?.error === 'string' ? j.error : j?.error?.message) || fb;

async function tokenCall(fields) {
  const r = await fetchT('https://accounts.spotify.com/api/token', { method: 'POST', headers: { 'Content-Type': 'application/x-www-form-urlencoded' }, body: formEncode(fields) });
  return { ok: r.ok, json: await r.json().catch(() => ({})) };
}

function signIn(openExternal) {
  const clientId = creds.clientId;
  if (!clientId) throw new AppError('Сначала укажи Spotify Client ID в настройках приложения.');
  const verifier = b64u(crypto.randomBytes(48));
  const challenge = b64u(crypto.createHash('sha256').update(verifier).digest());
  const state = b64u(crypto.randomBytes(18));
  const url = 'https://accounts.spotify.com/authorize?' + formEncode({ client_id: clientId, response_type: 'code', redirect_uri: REDIRECT, scope: SCOPE, state, code_challenge_method: 'S256', code_challenge: challenge });
  return new Promise((resolve, reject) => {
    let done = false;
    const finish = (err) => { if (done) return; done = true; clearTimeout(timer); srv.close(); err ? reject(err) : resolve(true); };
    const srv = http.createServer(async (q, r) => {
      const u = new URL(q.url, REDIRECT);
      if (u.pathname !== '/callback') { r.statusCode = 404; return r.end(); }
      const page = (t) => { r.setHeader('Content-Type', 'text/html; charset=utf-8'); r.end(`<body style="font:18px system-ui;background:#0a0a17;color:#fff;text-align:center;padding-top:20vh">${t}</body>`); };
      if (u.searchParams.get('state') !== state) { page('Проверка state не пройдена.'); return finish(new AppError('Проверка state не пройдена. Повтори вход в Spotify.')); }
      if (u.searchParams.get('error')) { page('Spotify отклонил авторизацию.'); return finish(new AppError(`Spotify отклонил авторизацию: ${u.searchParams.get('error')}`)); }
      const code = u.searchParams.get('code');
      if (!code) { page('Нет кода авторизации.'); return finish(new AppError('Spotify не вернул authorization code.')); }
      try {
        const t = await tokenCall({ client_id: clientId, grant_type: 'authorization_code', code, redirect_uri: REDIRECT, code_verifier: verifier });
        if (!t.ok || !t.json.access_token) throw new AppError(errMsg(t.json, 'Не удалось получить токен Spotify.'));
        creds.save(t.json.access_token, t.json.refresh_token, t.json.expires_in);
        page('Готово! Можно закрыть вкладку и вернуться в Playlist Player.'); finish();
      } catch (e) { page('Ошибка входа.'); finish(e); }
    });
    srv.on('error', (e) => finish(new AppError(e.code === 'EADDRINUSE' ? 'Порт 8888 занят — закрой программу, которая его использует, и повтори.' : e.message)));
    const timer = setTimeout(() => finish(new AppError('Время ожидания входа в Spotify истекло.')), 180000);
    srv.listen(8888, '127.0.0.1', () => openExternal(url));
  });
}

async function refreshIfNeeded() {
  if (!creds.exp || creds.exp - Date.now() / 1000 > 60 || !creds.refresh) return;
  const t = await tokenCall({ client_id: creds.clientId, grant_type: 'refresh_token', refresh_token: creds.refresh });
  if (!t.ok || !t.json.access_token) { creds.clear(); throw new AppError(errMsg(t.json, 'Сессия Spotify истекла. Подключи аккаунт заново.')); }
  creds.save(t.json.access_token, t.json.refresh_token || creds.refresh, t.json.expires_in);
}

async function get(p) {
  await refreshIfNeeded();
  if (!creds.access) throw new AppError('Сначала подключи Spotify в настройках.');
  const r = await fetchT('https://api.spotify.com/v1' + p, { headers: { Authorization: `Bearer ${creds.access}` } });
  if (!r.ok) {
    if (r.status === 401) creds.clear();
    if (r.status === 429) throw new AppError('Spotify ограничил частоту запросов. Попробуй чуть позже.');
    throw new AppError(errMsg(await r.json().catch(() => ({})), `Spotify API вернул ошибку ${r.status}.`));
  }
  return r.json();
}

function makeTrack(raw) {
  if (!raw?.id || !raw.name) return null;
  const artist = (raw.artists || []).map((a) => a.name).filter(Boolean).join(', ');
  return { source: 'spotify', artist: artist || 'Неизвестный исполнитель', title: raw.name, duration: Math.floor((raw.duration_ms || 0) / 1000),
    coverURL: raw.album?.images?.[0]?.url || null, spotifyID: raw.id, spotifyURL: `https://open.spotify.com/track/${raw.id}` };
}

async function accountPlaylists() {
  const out = []; let offset = 0;
  for (;;) {
    const p = await get(`/me/playlists?limit=50&offset=${offset}`);
    const items = p.items || [];
    for (const it of items) if (it?.id) out.push({ id: it.id, title: it.name || 'Spotify playlist', trackCount: it.items?.total ?? it.tracks?.total ?? 0, coverURL: it.images?.[0]?.url || null });
    offset += items.length;
    if (!items.length || offset >= (p.total ?? out.length)) break;
  }
  return out;
}
async function fetchPlaylist({ id, trackCount = 0 }) {
  const out = []; let offset = 0, total = trackCount || 1e9;
  while (offset < total) {
    const p = await get(`/playlists/${id}/items?limit=50&offset=${offset}`);
    const items = p.items || []; total = p.total ?? (total === 1e9 ? 0 : total);
    for (const e of items) { const t = makeTrack(e.item || e.track); if (t) out.push(t); }
    offset += items.length; if (!items.length) break;
  }
  return out;
}
async function savedTracks() {
  const out = []; let offset = 0;
  for (;;) {
    const p = await get(`/me/tracks?limit=50&offset=${offset}`);
    const items = p.items || [];
    for (const e of items) { const t = makeTrack(e.track); if (t) out.push(t); }
    offset += items.length;
    if (!items.length || offset >= (p.total ?? offset)) break;
  }
  return out;
}

module.exports = { creds, signIn, accountPlaylists, fetchPlaylist, savedTracks, REDIRECT };
