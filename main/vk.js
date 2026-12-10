'use strict';
// Порт VKClient.swift: анонимный токен web.api.vk.ru + мобильная веб-версия m.vk.ru для профилей.
const { UA, AppError, formEncode, fetchT, int, str } = require('./util');

const BASE = 'https://web.api.vk.ru/method';
const CLIENT_ID = '6287487';
const WEB_CLIENT = 'QbYic1K3lEV5kTGiqlq2';
const SCOPES = 'audio_anonymous,video_anonymous,photos_anonymous,profile_anonymous';
const VERSION = '5.289';
const MAX_TRACKS = 5000;

class Jar {
  constructor() { this.c = new Map([['remixaudio_show_alert_today', '0'], ['remixmdevice', '1920/1080/2/!!-!!!!']]); }
  header() { return [...this.c].map(([k, v]) => `${k}=${v}`).join('; '); }
  absorb(res) {
    for (const line of res.headers.getSetCookie?.() || []) {
      const [kv] = line.split(';'); const i = kv.indexOf('=');
      if (i > 0) { const k = kv.slice(0, i).trim(), v = kv.slice(i + 1).trim(); if (v) this.c.set(k, v); else this.c.delete(k); }
    }
  }
}

class VKClient {
  constructor() { this.jar = new Jar(); this.token = null; this.exp = 0; this.referer = 'https://vk.ru/'; this.webReady = false; }

  async req(url, { method = 'GET', form, headers = {}, follow = true } = {}) {
    let cur = url;
    for (let hop = 0; hop < 8; hop++) {
      const res = await fetchT(cur, {
        method: hop === 0 ? method : 'GET',
        body: hop === 0 && form ? formEncode(form) : undefined,
        redirect: 'manual',
        headers: { 'User-Agent': UA, 'Accept-Language': 'ru-RU,ru;q=0.9,en-US;q=0.8,en;q=0.7', Cookie: this.jar.header(),
          ...(form ? { 'Content-Type': 'application/x-www-form-urlencoded' } : {}), ...headers },
      });
      this.jar.absorb(res);
      if (follow && res.status >= 300 && res.status < 400 && res.headers.get('location')) { cur = new URL(res.headers.get('location'), cur).href; continue; }
      res.finalURL = cur;
      return res;
    }
    throw new AppError('VK: слишком много перенаправлений.');
  }

  async ensureToken() {
    if (this.token && Date.now() / 1000 < this.exp - 60) return this.token;
    try {
      await this.req('https://m.vk.ru/', { headers: { Accept: 'text/html' } }).catch(() => {});
      await this.req('https://vk.ru/al_index.php?act=modals', { method: 'POST', form: { act: 'modals', al: '1', module: 'audio' },
        headers: { Origin: 'https://vk.ru', Referer: this.referer, 'X-Requested-With': 'XMLHttpRequest' } }).catch(() => {});
      const form = { client_secret: WEB_CLIENT, client_id: CLIENT_ID, scopes: SCOPES, isApiOauthAnonymEnabled: 'false', version: '1', app_id: CLIENT_ID };
      if (this.token) form.anonymous_token = this.token;
      const res = await this.req('https://login.vk.ru/?act=get_anonym_token', { method: 'POST', form, headers: { Origin: 'https://vk.ru', Referer: 'https://vk.ru/' } });
      if (!res.ok) throw new AppError('VK вернул ошибку HTTP.');
      const obj = await res.json();
      const t = obj?.data?.access_token;
      if (obj?.type !== 'okay' || typeof t !== 'string' || !t.startsWith('anonym.'))
        throw new AppError('VK не выдал анонимный токен. Возможно, публичный API временно недоступен.');
      this.token = t; this.exp = int(obj.data.expired_at) ?? int(obj.data.expires) ?? 0;
      return t;
    } catch (e) {
      if (e instanceof AppError) throw e;
      throw new AppError('Не удалось получить анонимный токен VK. Проверь соединение.');
    }
  }

  async call(method, data) {
    const form = { ...data, access_token: await this.ensureToken() };
    let obj;
    try {
      const res = await this.req(`${BASE}/${method}?v=${VERSION}&client_id=${CLIENT_ID}`, { method: 'POST', form,
        headers: { Origin: 'https://vk.ru', Accept: 'application/json', Referer: this.referer } });
      if (!res.ok) throw new AppError('VK вернул ошибку HTTP.');
      obj = await res.json();
    } catch (e) { if (e instanceof AppError) throw e; throw new AppError(`Не удалось получить данные VK (${method}).`); }
    if (obj?.error) {
      const code = int(obj.error.error_code) ?? -1; const detail = str(obj.error.error_msg).trim();
      if ([5, 15, 18, 203].includes(code)) throw new AppError('VK не разрешил доступ к аудио. Проверь, что профиль или плейлист публичный.');
      if (code === 28) throw new AppError(`VK отклонил авторизацию приложения для метода ${method}: ${detail || 'ключ приложения недоступен'}.`);
      throw new AppError(`VK API вернул ошибку ${code} для метода ${method}${detail ? ': ' + detail.slice(0, 180) : ''}.`);
    }
    if (!obj || typeof obj !== 'object') throw new AppError('VK вернул ответ неизвестного формата.');
    return obj;
  }

  static items(p) {
    const r = p?.response;
    if (Array.isArray(r)) return r;
    if (r && typeof r === 'object') { if (Array.isArray(r.items)) return r.items; if (Array.isArray(r.audios)) return r.audios; }
    return [];
  }

  async fetchPlaylist({ owner, id, key, url }) {
    this.referer = (url || '').trim() || this.referer;
    const td = { owner_id: owner, playlist_id: id, extended: '1' }; if (key) td.access_key = key;
    const tp = await this.call('audio.getPlaylistById', td).catch(() => null);
    const pr = tp?.response && !Array.isArray(tp.response) ? tp.response : null;
    const accessKey = key || pr?.access_key || pr?.access_hash || null;
    const name = str(pr?.title).trim();
    let tracks = [];
    const direct = VKClient.items(tp || {});
    if (direct.length) {
      tracks = direct.map((it) => {
        const o = int(it.owner_id), i = int(it.id); if (o == null || i == null) return null;
        const ak = it.access_key || it.track_access_key;
        return makeTrack(it, it.audio_id || `${o}_${i}${ak ? '_' + ak : ''}`);
      }).filter(Boolean);
    }
    if (!tracks.length) {
      const entity = `${owner}_${id}${accessKey ? '_' + accessKey : ''}`;
      const ids = await this.call('audio.getIdsBySource', { source: 'playlist', entity_id: entity, ref: '' });
      const refs = ids?.response?.audios || [];
      if (refs.length > MAX_TRACKS) throw new AppError(`Плейлист больше ${MAX_TRACKS} треков.`);
      const audioIds = refs.map((r) => r.audio_id).filter((x) => typeof x === 'string' && x.length <= 200);
      if (!audioIds.length) throw new AppError('VK не вернул композиции. Проверь, что плейлист публичный.');
      const short = (s) => s.split('_').slice(0, 2).join('_');
      const fullByKey = {}; audioIds.forEach((a) => { fullByKey[short(a)] = a; });
      const fetched = [];
      for (let o = 0; o < audioIds.length; o += 50) {
        const p = await this.call('audio.getById', { audios: audioIds.slice(o, o + 50).join(',') });
        for (const it of VKClient.items(p)) { const t = makeTrack(it, fullByKey[`${int(it.owner_id) ?? 0}_${int(it.id) ?? 0}`]); if (t) fetched.push(t); }
      }
      if (!fetched.length) throw new AppError('VK не вернул метаданные аудиозаписей.');
      const pos = {}; audioIds.forEach((a, i) => { if (pos[short(a)] == null) pos[short(a)] = i; });
      tracks = fetched.map((t, i) => [t, i]).sort((a, b) => {
        const l = pos[vkKey(a[0].vkAudioId)] ?? Infinity, r = pos[vkKey(b[0].vkAudioId)] ?? Infinity;
        return l === r ? a[1] - b[1] : l - r;
      }).map((x) => x[0]);
    }
    if (tracks.length > MAX_TRACKS) throw new AppError(`Плейлист больше ${MAX_TRACKS} треков.`);
    if (!tracks.length) throw new AppError('VK не вернул композиции. Проверь, что плейлист публичный.');
    return { title: name ? name.slice(0, 120) : `Плейлист VK · ${id}`, coverURL: coverFrom(pr || {}), tracks };
  }

  async postWebAudio(values) {
    if (!this.webReady) {
      try {
        const res = await this.req('https://m.vk.ru/', { headers: { Accept: 'text/html' }, follow: false });
        if (res.status < 200 || res.status >= 300) throw new AppError('VK перенаправил инициализацию аудио. Возможно, для доступа требуется вход в аккаунт.');
        this.webReady = true;
      } catch (e) { if (e instanceof AppError) throw e; throw new AppError('Не удалось инициализировать анонимную сессию VK: проверь соединение.'); }
    }
    try {
      const res = await this.req('https://m.vk.ru/audio', { method: 'POST', form: values, follow: false, headers: {
        Origin: 'https://vk.ru', Referer: 'https://m.vk.ru/', 'X-Requested-With': 'XMLHttpRequest', Accept: 'application/json, text/javascript, */*; q=0.01' } });
      if (res.status >= 300 && res.status < 400) throw new AppError('VK перенаправил запрос музыки на страницу авторизации. Анонимный доступ к разделу профиля не подтверждён.');
      if (!res.ok) throw new AppError(`VK вернул HTTP ${res.status} при загрузке списка музыки.`);
      const text = await res.text();
      try { const j = JSON.parse(text); if (j && typeof j === 'object') return j; } catch {}
      throw new AppError('VK вернул не JSON при загрузке музыки. Возможно, сервер требует авторизацию.');
    } catch (e) { if (e instanceof AppError) throw e; throw new AppError('Не удалось загрузить список музыки VK: проверь соединение.'); }
  }

  async loadProfilePage(ownerID, offset) {
    const payload = await this.postWebAudio({ act: 'load_section', owner_id: String(ownerID), playlist_id: '-1', offset: String(offset), type: 'playlist', access_hash: '', is_loading_all: '1' });
    if (Array.isArray(payload.data) && (payload.data.length === 0 || payload.data[0] === null))
      throw new AppError('VK не предоставил анонимный доступ к списку аудиозаписей. Сам профиль может быть публичным, но этот раздел требует авторизации.');
    const find = (v, d = 0) => {
      if (d > 6 || v == null) return null;
      if (Array.isArray(v)) { for (const n of v) { const s = find(n, d + 1); if (s) return s; } return null; }
      if (typeof v === 'object') {
        if (Array.isArray(v.list)) return v;
        for (const k of ['data', 'payload']) { const s = find(v[k], d + 1); if (s) return s; }
      }
      return null;
    };
    const sec = find(payload.data) || find(payload.payload);
    if (!sec) throw new AppError(`VK изменил формат ответа списка музыки (поля: ${Object.keys(payload).sort().join(', ') || 'нет'}).`);
    const ids = sec.list.map((row) => {
      if (!Array.isArray(row) || row.length <= 13) return null;
      const a = str(row[0]), o = str(row[1]), h = str(row[13]).split('/').filter(Boolean);
      if (int(a) == null || int(o) == null || h.length < 6) return null;
      return `${o}_${a}_${h[2]}_${h[5]}`;
    }).filter(Boolean);
    return { ids, hasMore: sec.hasMore === true };
  }

  async fetchProfile({ screenName, url }) {
    this.referer = (url || '').trim() || this.referer;
    const rp = await this.call('utils.resolveScreenName', { screen_name: screenName });
    const r = rp?.response; const type = r?.type; const oid = int(r?.object_id);
    if (!r || !oid || oid <= 0 || !['user', 'group', 'page'].includes(type)) throw new AppError('VK не смог определить профиль по этой ссылке.');
    const ownerID = type === 'user' ? oid : -oid;
    const dp = await this.call(type === 'user' ? 'users.get' : 'groups.getById', type === 'user' ? { user_ids: String(oid) } : { group_id: String(oid) }).catch(() => null);
    const d = VKClient.items(dp || {})[0];
    const display = (type === 'user' ? [d?.first_name, d?.last_name].filter(Boolean).join(' ') : str(d?.name)).trim();

    const all = []; let offset = 0;
    while (all.length < MAX_TRACKS) {
      const page = await this.loadProfilePage(ownerID, offset);
      all.push(...page.ids);
      if (!page.hasMore || !page.ids.length) break;
      offset += 2000;
    }
    if (all.length > MAX_TRACKS) throw new AppError(`В профиле больше ${MAX_TRACKS} аудиозаписей. Импортируй публичный плейлист VK.`);
    const uniq = [...new Set(all)];
    if (!uniq.length) throw new AppError('VK предоставил доступ к разделу, но не вернул в нём аудиозаписей.');
    const byKey = {};
    for (let b = 0; b < uniq.length; b += 10) {
      const batch = uniq.slice(b, b + 10);
      const p = await this.postWebAudio({ act: 'reload_audio', ids: batch.join(',') });
      const rows = Array.isArray(p.data?.[0]) ? p.data[0] : [];
      for (const row of rows) {
        if (!Array.isArray(row) || row.length <= 5) continue;
        const key = `${str(row[1])}_${str(row[0])}`;
        const full = batch.find((x) => x.split('_').slice(0, 2).join('_') === key); if (!full) continue;
        const item = { id: int(row[0]) ?? 0, owner_id: int(row[1]) ?? 0, title: decodeHTML(str(row[3])), artist: decodeHTML(str(row[4])), duration: int(row[5]) ?? 0 };
        if (row.length > 14) { const c = str(row[14]).split(',').filter((x) => x.startsWith('https://')).pop(); if (c) item.photo_600 = c; }
        const t = makeTrack(item, full); if (t) byKey[key] = t;
      }
    }
    const ordered = uniq.map((f) => { const p = f.split('_'); return byKey[`${p[0]}_${p[1]}`]; }).filter(Boolean);
    if (!ordered.length) throw new AppError('VK не предоставил публичные аудиозаписи этого профиля. Проверь настройки приватности и доступность раздела «Музыка».');
    return { title: `${(display || screenName).slice(0, 100)} — VK`, tracks: ordered };
  }

  async fetchTrack({ owner, id, key, url }) {
    this.referer = (url || '').trim() || this.referer;
    const audioId = `${owner}_${id}${key ? '_' + key : ''}`;
    const p = await this.call('audio.getById', { audios: audioId });
    const it = VKClient.items(p)[0]; const t = it && makeTrack(it, audioId);
    if (!t) throw new AppError('VK не вернул аудиозапись. Возможно, она недоступна.');
    t.addedManually = true;
    return t;
  }

  async streamInfo(audioId) {
    if (!/^-?\d+_\d+(?:_[A-Za-z0-9]+){0,2}$/.test(audioId)) throw new AppError('Некорректный идентификатор аудиозаписи VK.');
    const parts = audioId.split('_');
    if (parts.length === 4) {
      try {
        const wp = await this.postWebAudio({ act: 'reload_audio', ids: audioId });
        const row = wp.data?.[0]?.[0]; const cand = Array.isArray(row) && row.length > 2 ? str(row[2]) : '';
        if (cand && !cand.includes('audio_api_unavailable') && cand.startsWith('https://')) return { url: cand, format: cand.includes('.m3u8') ? 'hls_ts' : 'mp3' };
      } catch {}
    }
    let item = null;
    for (const c of [parts.slice(0, 3).join('_'), parts.slice(0, 2).join('_')]) {
      if (item) break;
      try { item = VKClient.items(await this.call('audio.getById', { audios: c }))[0] || null; } catch {}
    }
    if (!item) throw new AppError('VK не вернул аудиозапись. Возможно, она недоступна.');
    const streams = Array.isArray(item.audio_streams) ? item.audio_streams : [];
    for (const f of ['mp3', 'hls_ts']) {
      let c = streams.find((s) => s.type === f)?.url;
      if (!c && f === 'mp3') c = item.url;
      if (typeof c === 'string' && c.trim().startsWith('https://')) return { url: c.trim(), format: f };
    }
    if (item.content_restricted != null) throw new AppError('VK не предоставил поток (ограничение доступа).');
    throw new AppError('VK не предоставил аудиопоток для этой композиции.');
  }
}

const vkKey = (id) => (id || '').split('_').slice(0, 2).join('_');

function decodeHTML(s) {
  const named = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: ' ' };
  return s.replace(/<[^>]*>/g, '')
    .replace(/&(#x[0-9a-f]+|#\d+|[a-z]+);/gi, (m, e) => {
      if (e[0] === '#') { const n = e[1].toLowerCase() === 'x' ? parseInt(e.slice(2), 16) : parseInt(e.slice(1), 10); return Number.isFinite(n) ? String.fromCodePoint(n) : m; }
      return named[e.toLowerCase()] ?? m;
    }).replace(/\u00a0/g, ' ').trim();
}

const COVER_KEYS = ['photo_1200', 'photo_1000', 'photo_800', 'photo_600', 'photo_540', 'photo_500', 'photo_400', 'photo_300', 'photo_270', 'photo_200',
  'photo_135', 'photo_68', 'photo', 'photo_url', 'cover_url', 'cover', 'cover_uri', 'image_url', 'image', 'thumb_src', 'src', 'url'];
function coverFrom(item) {
  const cands = [];
  const collect = (v, image) => {
    if (typeof v === 'string') { if (image) cands.push(v.trim()); return; }
    if (Array.isArray(v)) return v.forEach((x) => collect(x, image));
    if (!v || typeof v !== 'object') return;
    for (const k of COVER_KEYS) { if (!image && (k === 'url' || k === 'src')) continue; if (v[k] != null) collect(v[k], true); }
    for (const [k, n] of Object.entries(v)) {
      if (COVER_KEYS.includes(k) || k === 'audio_streams' || typeof n !== 'object' || n === null) continue;
      collect(n, image || ['cover', 'thumb', 'photo', 'image', 'artwork', 'album'].some((m) => k.toLowerCase().includes(m)));
    }
  };
  collect(item, false);
  const trusted = ['vk.com', 'userapi.com', 'vkuseraudio.net', 'vkuserphoto.ru', 'okcdn.ru'];
  for (let v of cands) {
    if (v.length > 2048) continue;
    if (v.startsWith('//')) v = 'https:' + v;
    try { const u = new URL(v); if (u.protocol === 'https:' && trusted.some((t) => u.hostname === t || u.hostname.endsWith('.' + t))) return v; } catch {}
  }
  return null;
}

function makeTrack(item, audioId) {
  const owner = int(item.owner_id), id = int(item.id);
  if (owner == null || id == null) return null;
  const artist = str(item.artist).trim(), title = str(item.title).trim();
  if (!artist || !title || artist.toLowerCase() === 'null' || title.toLowerCase() === 'null') return null;
  return { source: 'vk', artist, title, duration: Math.max(0, int(item.duration) ?? 0), coverURL: coverFrom(item), vkAudioId: audioId || `${owner}_${id}` };
}

async function expandShort(raw) {
  try {
    const u = new URL(raw.trim().startsWith('http') ? raw.trim() : 'https://' + raw.trim());
    if (!['vk.cc', 'vk.link'].includes(u.hostname.toLowerCase())) return raw;
    const r = await fetchT(u.href, { headers: { 'User-Agent': UA } }); return r.url || raw;
  } catch { return raw; }
}

module.exports = { VKClient, decodeHTML, expandShort };
