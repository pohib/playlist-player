// Порт LibraryStore.swift: локальная библиотека, операции с плейлистами, импорт, синхронизация
import { uuid, emitter, debounce, unwrap } from './util.js';
import { TrackMatcher as M } from './matching.js';
import { VKURL, YandexURL } from './urls.js';

export const FAVORITES_ID = 'favorites';
const api = () => window.api;

// ---------- модель трека ----------
export const vkKey = (t) => (t.vkAudioId ? t.vkAudioId.split('_').slice(0, 2).join('_') : null);
export const identityKey = (t) => t.ymId ? `ym:${t.ymId}` : t.spotifyID ? `spotify:${t.spotifyID}` : t.vkAudioId ? `vk:${vkKey(t)}` : null;
export const favoriteKey = (t) => t.vkAudioId ? `vk:${vkKey(t)}` : t.ymId ? `ym:${t.ymId}` : t.spotifyID ? `spotify:${t.spotifyID}`
  : `meta:${t.artist.toLowerCase()}|${t.title.toLowerCase()}|${t.duration}`;
export const isPlayable = (t) => !!(t.localPath || t.vkAudioId || (t.source === 'yandex' && t.ymId));
export const isOfflineTrack = (t) => !!t.localPath && (t.isOfflineDownload || !!t.vkAudioId || t.source === 'yandex' || t.source === 'spotify');
export const downloadable = (p) => p.tracks.filter((t) => t.vkAudioId || t.source === 'yandex');
export const playable = (p) => p.tracks.filter(isPlayable);
export const totalSeconds = (p) => p.tracks.reduce((a, t) => a + (t.duration || 0), 0);
export const withId = (t) => ({ id: uuid(), ...t });

export function sourceLabel(p) {
  if (p.spotifyID || p.tracks.some((t) => t.source === 'spotify')) return 'Spotify';
  if (!p.sourceURL) return '';
  return YandexURL.isPlaylist(p.sourceURL) ? 'Яндекс' : 'VK';
}

export class LibraryStore {
  constructor() { this.playlists = []; this.busy = null; this.lastLocalImportError = null; this.ev = emitter(); this._save = debounce(() => this.flush(), 400); }
  on(ev, fn) { return this.ev.on(ev, fn); }
  changed() { this.ev.emit('change'); }

  async load() {
    try { const r = await api().kv.get('library'); if (r.ok && Array.isArray(r.v)) this.playlists = r.v; } catch {}
    let normalized = false;
    for (const playlist of this.playlists) for (const track of playlist.tracks || []) {
      if (typeof track.title !== 'string' || !track.title.trim() || track.title.trim().toLowerCase() === 'null') { track.title = 'Без названия'; normalized = true; }
    }
    if (normalized) this.save();
    this.changed();
    this.verifyFiles();
  }
  async flush() { try { await api().kv.set('library', this.playlists); } catch (e) { console.error('save failed', e); } }
  save() { this._save(); this.changed(); }
  mutate(id, fn) { const p = this.playlist(id); if (!p) return; fn(p); this.save(); }
  setBusy(b) { this.busy = b; this.ev.emit('busy', b); }

  /** Фоновая проверка: пропавшие скачанные файлы VK/Яндекс сбрасываются, трек играет онлайн. */
  async verifyFiles() {
    const all = this.playlists.flatMap((p) => p.tracks).filter((t) => t.localPath);
    let dirty = false;
    for (let i = 0; i < all.length; i += 60) {
      await Promise.all(all.slice(i, i + 60).map(async (t) => {
        const r = await api().fileExists(t.localPath); if (r.ok && !r.v && (t.vkAudioId || t.ymId)) { delete t.localPath; delete t.isOfflineDownload; dirty = true; }
      }));
    }
    if (dirty) this.save();
  }

  // ---------- порядок / закрепление ----------
  get ordered() {
    const fav = this.playlists.filter((p) => p.id === FAVORITES_ID);
    const reg = this.playlists.map((p, i) => [p, i]).filter(([p]) => p.id !== FAVORITES_ID).sort(([a, ai], [b, bi]) => {
      if (!!a.isPinned !== !!b.isPinned) return a.isPinned ? -1 : 1;
      const lo = a.playlistOrder ?? ai, ro = b.playlistOrder ?? bi; return lo === ro ? ai - bi : lo - ro;
    }).map(([p]) => p);
    return [...fav, ...reg];
  }
  _reindex(list) { list.forEach((p, i) => { p.playlistOrder = i; }); }
  setPinned(id, pinned) { if (id === FAVORITES_ID) return; this.mutate(id, (p) => { p.isPinned = pinned; }); this._reindex(this.ordered.filter((p) => p.id !== FAVORITES_ID)); this.save(); }
  movePlaylist(id, offset) {
    if (id === FAVORITES_ID) return;
    const o = this.ordered.filter((p) => p.id !== FAVORITES_ID); const s = o.findIndex((p) => p.id === id), d = s + offset;
    if (s < 0 || d < 0 || d >= o.length || !!o[s].isPinned !== !!o[d].isPinned) return;
    const [it] = o.splice(s, 1); o.splice(d, 0, it); this._reindex(o); this.save();
  }
  /** перетаскивание: поставить `id` на место `targetId` (в пределах закреплённых/обычных) */
  dropPlaylist(id, targetId) {
    if (id === targetId || id === FAVORITES_ID || targetId === FAVORITES_ID) return;
    const o = this.ordered.filter((p) => p.id !== FAVORITES_ID); const s = o.findIndex((p) => p.id === id), t = o.findIndex((p) => p.id === targetId);
    if (s < 0 || t < 0 || !!o[s].isPinned !== !!o[t].isPinned) return;
    const [it] = o.splice(s, 1); o.splice(t, 0, it); this._reindex(o); this.save();
  }

  playlist(id) { return this.playlists.find((p) => p.id === id) || null; }
  trackOwner(trackId) { return this.playlists.find((p) => p.tracks.some((t) => t.id === trackId)) || null; }

  // ---------- файлы ----------
  async _rmFiles(tracks) { const paths = tracks.flatMap((t) => [t.localPath, t.coverPath]).filter(Boolean); if (paths.length) await api().removeFiles(paths); }

  createLocal(title) {
    const p = { id: uuid(), title: title.trim() || 'Новый плейлист', tracks: [] };
    this.playlists.unshift(p); this.save(); return p.id;
  }
  async deletePlaylist(id) {
    const p = this.playlist(id); if (!p) return;
    if (p.customCover) await api().removeFiles([p.customCover]);
    const trackArtwork = p.tracks.map((t) => t.customCoverPath).filter(Boolean);
    if (trackArtwork.length) await api().removeFiles(trackArtwork);
    await api().removePlaylistDir(id);
    this.playlists = this.playlists.filter((x) => x.id !== id); this.save();
  }
  renamePlaylist(id, title) { const t = title.trim(); if (t) this.mutate(id, (p) => { p.title = t; }); }
  async setCover(id) {
    const r = await api().pickImage(); if (!r.ok || !r.v) return false;
    const old = this.playlist(id)?.customCover; if (old) await api().removeFiles([old]);
    this.mutate(id, (p) => { p.customCover = r.v; }); return true;
  }
  async removeCover(id) { const old = this.playlist(id)?.customCover; if (old) await api().removeFiles([old]); this.mutate(id, (p) => { delete p.customCover; }); }

  async deleteTracks(ids, id) {
    const set = new Set(ids); const p = this.playlist(id); if (!p) return;
    const removed = p.tracks.filter((t) => set.has(t.id));
    await this._rmFiles(removed.filter((t) => isOfflineTrack(t) || t.customCoverPath));
    await api().removeFiles(removed.map((t) => t.customCoverPath).filter(Boolean));
    this.mutate(id, (pl) => { pl.tracks = pl.tracks.filter((t) => !set.has(t.id)); });
  }
  moveTrack(id, from, to) { this.mutate(id, (p) => { const [t] = p.tracks.splice(from, 1); p.tracks.splice(to, 0, t); }); }
  sortTracks(id, key) {
    this.mutate(id, (p) => {
      if (key === 'reverse') { p.tracks.reverse(); return; }
      const col = new Intl.Collator('ru', { sensitivity: 'base' });
      p.tracks = p.tracks.map((t, i) => [t, i]).sort(([a, ai], [b, bi]) => {
        const c = key === 'title' ? col.compare(a.title, b.title) : key === 'artist' ? col.compare(a.artist, b.artist) : a.duration - b.duration;
        return c || ai - bi;
      }).map(([t]) => t);
    });
  }
  updateTrack(trackId, id, title, artist) {
    const t = title.trim(), a = artist.trim(); if (!t) return;
    this.mutate(id, (p) => { const x = p.tracks.find((k) => k.id === trackId); if (x) { x.title = t; x.artist = a || 'Неизвестный исполнитель'; } });
  }
  async setTrackCover(trackId, id) {
    const track = this.playlist(id)?.tracks.find((item) => item.id === trackId); if (!track) return false;
    const result = await api().pickImage(); if (!result.ok || !result.v) return false;
    const previous = track.customCoverPath;
    this.mutate(id, (p) => { const item = p.tracks.find((x) => x.id === trackId); if (item) item.customCoverPath = result.v; });
    if (previous) await api().removeFiles([previous]);
    return true;
  }
  async resetTrackCover(trackId, id) {
    const track = this.playlist(id)?.tracks.find((item) => item.id === trackId); if (!track?.customCoverPath) return false;
    const previous = track.customCoverPath;
    this.mutate(id, (p) => { const item = p.tracks.find((x) => x.id === trackId); if (item) delete item.customCoverPath; });
    await api().removeFiles([previous]); return true;
  }
  setDuration(trackId, seconds) {
    for (const p of this.playlists) { const t = p.tracks.find((x) => x.id === trackId); if (t && !t.duration) { t.duration = Math.round(seconds); this._save(); return; } }
  }

  async _clone(t, destId, move) {
    const c = { ...t, id: uuid() };
    if (t.customCoverPath) {
      const cover = await api().transferFile({ src: t.customCoverPath, playlistId: destId, move });
      if (cover.ok && cover.v) c.customCoverPath = cover.v; else delete c.customCoverPath;
    }
    if (t.localPath && (t.isOfflineDownload || isOfflineTrack(t))) {
      const r = await api().transferFile({ src: t.localPath, playlistId: destId, move });
      if (r.ok && r.v) c.localPath = r.v; else { delete c.localPath; delete c.isOfflineDownload; }
    }
    return c;
  }
  async transferTracks(ids, fromId, toId, move) {
    const set = new Set(ids); const src = this.playlist(fromId), dest = this.playlist(toId);
    if (!src || !dest || fromId === toId) return 0;
    const destKeys = new Set(dest.tracks.map(identityKey).filter(Boolean));
    const added = [], remove = new Set();
    for (const t of src.tracks.filter((x) => set.has(x.id))) {
      const k = identityKey(t);
      if (k && destKeys.has(k)) { if (move) { await this._rmFiles([t].filter(isOfflineTrack)); remove.add(t.id); } continue; }
      added.push(await this._clone(t, toId, move)); if (move) remove.add(t.id);
    }
    this.mutate(toId, (p) => { p.tracks.unshift(...added); });
    if (move) this.mutate(fromId, (p) => { p.tracks = p.tracks.filter((t) => !remove.has(t.id)); });
    return added.length;
  }
  async duplicatePlaylist(id) {
    const src = this.playlist(id); if (!src) return null;
    const copy = { ...structuredClone({ ...src, tracks: [] }), id: uuid(), title: `${src.title} (копия)`, isPinned: undefined, playlistOrder: undefined };
    copy.tracks = []; for (const t of src.tracks) copy.tracks.push(await this._clone(t, copy.id, false));
    if (src.customCover) { const r = await api().transferFile({ src: src.customCover, playlistId: 'covers-copy', move: false }); if (r.ok && r.v) copy.customCover = r.v; }
    this.playlists.unshift(copy); this.save(); return copy.id;
  }

  // ---------- избранное ----------
  isFavorite(t) { return !!this.playlist(FAVORITES_ID)?.tracks.some((x) => favoriteKey(x) === favoriteKey(t)); }
  async toggleFavorite(t) {
    if (!this.playlist(FAVORITES_ID)) this.playlists.unshift({ id: FAVORITES_ID, title: 'Избранное', tracks: [] });
    const fav = this.playlist(FAVORITES_ID); const ex = fav.tracks.find((x) => favoriteKey(x) === favoriteKey(t));
    if (ex) { await this._rmFiles([ex].filter(isOfflineTrack)); this.mutate(FAVORITES_ID, (p) => { p.tracks = p.tracks.filter((x) => x.id !== ex.id); }); }
    else { const c = await this._clone(t, FAVORITES_ID, false); c.addedManually = true; this.mutate(FAVORITES_ID, (p) => { p.tracks.unshift(c); }); }
  }

  // ---------- офлайн ----------
  markDownloaded(trackId, id, path, coverPath = null) { this.mutate(id, (p) => { const t = p.tracks.find((x) => x.id === trackId); if (t) { t.localPath = path; t.isOfflineDownload = true; if (coverPath) t.coverPath = coverPath; } }); }
  async removeDownload(trackId, id) {
    const t = this.playlist(id)?.tracks.find((x) => x.id === trackId); if (!t || !isOfflineTrack(t)) return false;
    await this._rmFiles([t]); this.mutate(id, () => { delete t.localPath; delete t.coverPath; delete t.isOfflineDownload; }); return true;
  }
  async removeDownloads(id) {
    const p = this.playlist(id); if (!p) return 0; const list = p.tracks.filter(isOfflineTrack);
    await this._rmFiles(list); this.mutate(id, () => list.forEach((t) => { delete t.localPath; delete t.coverPath; delete t.isOfflineDownload; })); return list.length;
  }

  // ---------- импорт по ссылке ----------
  singlesId() {
    const ex = this.playlists.find((p) => p.isSinglesBucket); if (ex) return ex.id;
    const id = this.createLocal('Отдельные треки'); this.mutate(id, (p) => { p.isSinglesBucket = true; }); return id;
  }
  async expand(link) { if (!VKURL.isShort(link)) return link; const r = await api().vk.expandShort(link); return r.ok ? r.v : link; }

  async importLink(link) {
    const expanded = await this.expand(link);
    if (YandexURL.isPlaylist(expanded)) return this.importYandexPlaylist(expanded);
    if (YandexURL.isTrack(expanded)) { const id = this.singlesId(); await this.addTrackByLink(expanded, id); return id; }
    if (VKURL.parsePlaylist(expanded)) return this.importVKPlaylist(expanded);
    if (VKURL.parseTrack(expanded)) { const id = this.singlesId(); await this.addTrackByLink(expanded, id); return id; }
    if (VKURL.parseProfile(expanded)) return this.importVKProfile(expanded);
    throw new Error('Не похоже на ссылку на публичный профиль, плейлист или трек VK или Яндекс Музыки.');
  }

  async addTrackByLink(link, id) {
    const expanded = await this.expand(link); let track;
    const ym = YandexURL.parse(expanded);
    if (ym?.type === 'track') track = await unwrap(api().ym.fetchTrack({ id: ym.id, albumId: ym.albumId }));
    else { const r = VKURL.parseTrack(expanded); if (!r) throw new Error('Не похоже на ссылку на трек VK.'); track = await unwrap(api().vk.fetchTrack({ ...r, url: expanded })); }
    const p = this.playlist(id); if (!p) throw new Error('Плейлист не найден.');
    track = withId(track); const k = identityKey(track);
    if (k && p.tracks.some((t) => identityKey(t) === k)) return false;
    this.mutate(id, (pl) => { pl.tracks.unshift(track); }); return true;
  }

  _merge(oldTracks, incoming) {
    const prev = new Map(oldTracks.map((t) => [identityKey(t), t]).filter(([k]) => k));
    return incoming.map((t) => { const o = prev.get(identityKey(t)); return o ? { ...t, id: o.id, localPath: o.localPath, isOfflineDownload: o.isOfflineDownload } : t; });
  }

  async importVKProfile(url) {
    const screen = VKURL.parseProfile(url); if (!screen) throw new Error('Не похоже на ссылку на профиль VK.');
    const canonical = `https://vk.ru/${screen}`;
    const r = await unwrap(api().vk.fetchProfile({ screenName: screen, url: canonical }));
    const tracks = r.tracks.map(withId);
    const ex = this.playlists.find((p) => p.sourceURL && VKURL.parseProfile(p.sourceURL) === screen);
    if (ex) {
      this.mutate(ex.id, (p) => {
        p.sourceURL = canonical; p.lastSyncedAt = Date.now();
        const retained = p.tracks.filter((t) => t.addedManually || !t.vkAudioId);
        p.tracks = [...this._merge(p.tracks, tracks), ...retained];
      }); return ex.id;
    }
    const p = { id: uuid(), title: r.title, sourceURL: canonical, tracks, lastSyncedAt: Date.now() };
    this.playlists.unshift(p); this.save(); return p.id;
  }
  async importVKPlaylist(url) {
    const ref = VKURL.parsePlaylist(url); if (!ref) throw new Error('Не похоже на ссылку на плейлист VK.');
    const canonical = VKURL.canonicalPlaylist(ref);
    const ex = this.playlists.find((p) => { const x = p.sourceURL && VKURL.parsePlaylist(p.sourceURL); return x && x.owner === ref.owner && x.id === ref.id; });
    if (ex) { await this.syncPlaylist(ex.id); return ex.id; }
    const r = await unwrap(api().vk.fetchPlaylist({ ...ref, url: canonical }));
    const p = { id: uuid(), title: r.title, sourceURL: canonical, coverURL: r.coverURL || undefined, tracks: r.tracks.map(withId), lastSyncedAt: Date.now() };
    this.playlists.unshift(p); this.save(); return p.id;
  }
  async importYandexPlaylist(url) {
    const key = YandexURL.playlistKey(url);
    const ex = key && this.playlists.find((p) => p.sourceURL && YandexURL.playlistKey(p.sourceURL) === key);
    if (ex) { await this.syncPlaylist(ex.id); return ex.id; }
    const r = await unwrap(api().ym.fetchPlaylist(YandexURL.parse(url)));
    const p = { id: uuid(), title: r.title, sourceURL: url.trim(), tracks: r.tracks.map(withId), lastSyncedAt: Date.now() };
    this.playlists.unshift(p); this.save(); this.autoMatchFromLibrary(p.id); return p.id;
  }
  async importSpotifyPlaylist(remote) {
    const tracks = (await unwrap(api().sp.fetchPlaylist({ id: remote.id, trackCount: remote.trackCount }))).map(withId);
    const ex = this.playlists.find((p) => p.spotifyID === remote.id);
    if (ex) { this.mutate(ex.id, (p) => { p.tracks = this._merge(p.tracks, tracks); p.title = remote.title; p.sourceURL = `https://open.spotify.com/playlist/${remote.id}`; p.lastSyncedAt = Date.now(); }); return ex.id; }
    const p = { id: uuid(), title: remote.title, sourceURL: `https://open.spotify.com/playlist/${remote.id}`, tracks, lastSyncedAt: Date.now(), spotifyID: remote.id };
    this.playlists.unshift(p); this.save(); return p.id;
  }
  async importSpotifySaved() {
    const sid = 'spotify-saved-tracks';
    const tracks = (await unwrap(api().sp.savedTracks())).map(withId);
    if (!tracks.length) throw new Error('В сохранённых треках Spotify ничего не найдено.');
    const ex = this.playlists.find((p) => p.spotifyID === sid);
    if (ex) { this.mutate(ex.id, (p) => { p.tracks = this._merge(p.tracks, tracks); p.lastSyncedAt = Date.now(); }); return ex.id; }
    const p = { id: uuid(), title: 'Медиатека Spotify', sourceURL: 'https://open.spotify.com/collection/tracks', tracks, lastSyncedAt: Date.now(), spotifyID: sid };
    this.playlists.unshift(p); this.save(); return p.id;
  }

  // ---------- синхронизация ----------
  async syncPlaylist(id, matchSourceOrder = false) {
    const p = this.playlist(id); if (!p) throw new Error('Плейлист не найден.');
    let remote;
    if (p.spotifyID) {
      remote = p.spotifyID === 'spotify-saved-tracks' ? await unwrap(api().sp.savedTracks())
        : await unwrap(api().sp.fetchPlaylist({ id: p.spotifyID, trackCount: p.tracks.length }));
    } else if (p.sourceURL && YandexURL.isPlaylist(p.sourceURL)) remote = (await unwrap(api().ym.fetchPlaylist(YandexURL.parse(p.sourceURL)))).tracks;
    else if (p.sourceURL && VKURL.parseProfile(p.sourceURL) && !VKURL.parsePlaylist(p.sourceURL))
      remote = (await unwrap(api().vk.fetchProfile({ screenName: VKURL.parseProfile(p.sourceURL), url: p.sourceURL }))).tracks;
    else if (p.sourceURL) { const ref = VKURL.parsePlaylist(p.sourceURL); if (!ref) throw new Error('У этого плейлиста нет источника для обновления.'); remote = (await unwrap(api().vk.fetchPlaylist({ ...ref, url: p.sourceURL }))).tracks; }
    else throw new Error('У этого плейлиста нет источника для обновления.');
    remote = remote.map((t) => (t.id ? t : withId(t)));

    const result = { added: 0, removed: 0 };
    const gone = [];
    this.mutate(id, (pl) => {
      const remoteKeys = new Set(remote.map(identityKey).filter(Boolean));
      if (pl.removeMissingOnSync) {
        const g = pl.tracks.filter((t) => { const k = identityKey(t); return k && !t.addedManually && !remoteKeys.has(k); });
        gone.push(...g); const ids = new Set(g.map((t) => t.id)); pl.tracks = pl.tracks.filter((t) => !ids.has(t.id)); result.removed = g.length;
      }
      const localKeys = new Set(pl.tracks.map(identityKey).filter(Boolean));
      const pending = new Map(); const leading = []; let last = null;
      for (const r of remote) {
        const k = identityKey(r); if (!k) continue;
        if (localKeys.has(k)) last = k;
        else if (last) { (pending.get(last) || pending.set(last, []).get(last)).push(r); result.added++; }
        else { leading.push(r); result.added++; }
      }
      if (pending.size || leading.length) {
        const merged = [...leading];
        for (const t of pl.tracks) { merged.push(t); const k = identityKey(t); if (k && pending.has(k)) { merged.push(...pending.get(k)); pending.delete(k); } }
        pl.tracks = merged;
      }
      if (matchSourceOrder) {
        const order = new Map(); remote.forEach((r, i) => { const k = identityKey(r); if (k && !order.has(k)) order.set(k, i); });
        const inSrc = pl.tracks.map((t, i) => [t, i]).filter(([t]) => order.has(identityKey(t))).sort(([a, ai], [b, bi]) => (order.get(identityKey(a)) - order.get(identityKey(b))) || ai - bi).map(([t]) => t);
        pl.tracks = [...inSrc, ...pl.tracks.filter((t) => !order.has(identityKey(t)))];
      }
      pl.lastSyncedAt = Date.now();
    });
    await this._rmFiles(gone.filter(isOfflineTrack));
    if (p.sourceURL && YandexURL.isPlaylist(p.sourceURL)) this.autoMatchFromLibrary(id);
    return result;
  }
  setRemoveMissing(v, id) { this.mutate(id, (p) => { p.removeMissingOnSync = v; }); }

  // ---------- привязка звука ----------
  async linkVKTrack(trackId, id, url) {
    const expanded = await this.expand(url); const ref = VKURL.parseTrack(expanded);
    if (!ref) throw new Error('Не похоже на ссылку на трек VK.');
    const vk = await unwrap(api().vk.fetchTrack({ ...ref, url: expanded }));
    this.mutate(id, (p) => { const t = p.tracks.find((x) => x.id === trackId); if (!t) return; t.vkAudioId = vk.vkAudioId; if (!t.duration) t.duration = vk.duration; if (!t.coverURL) t.coverURL = vk.coverURL; });
  }
  async linkFile(trackId, id, path, meta) {
    this.mutate(id, (p) => { const t = p.tracks.find((x) => x.id === trackId); if (!t) return; t.localPath = path; if (!t.duration) t.duration = meta?.duration || 0; if (!t.coverPath && meta?.coverPath) t.coverPath = meta.coverPath; });
    return true;
  }

  // ---------- локальные файлы ----------
  async addLocalFiles(paths, id) {
    if (!paths.length) return 0;
    const out = []; const fails = [];
    for (let i = 0; i < paths.length; i += 20) {
      this.setBusy({ title: `Импорт файлов: ${Math.min(i + 20, paths.length)} из ${paths.length}`, fraction: i / paths.length });
      const r = await api().readMetadata(paths.slice(i, i + 20));
      if (!r.ok) { fails.push(r.error); continue; }
      for (const m of r.v) out.push(withId({ source: 'local', artist: m.artist || 'Неизвестный исполнитель', title: m.title || m.path.split(/[\\/]/).pop(), duration: m.duration || 0, localPath: m.path, coverPath: m.coverPath || undefined }));
    }
    this.setBusy(null);
    this.lastLocalImportError = fails.length ? fails.slice(0, 3).join('\n') : null;
    if (out.length) this.mutate(id, (p) => { p.tracks.unshift(...out); });
    return out.length;
  }
  async importLocalTracks(paths) { return this.addLocalFiles(paths, this.singlesId()); }
  async importFolders(roots) {
    let pc = 0, tc = 0;
    for (const root of roots) {
      this.setBusy({ title: `Сканирую «${root.split(/[\\/]/).pop()}»…`, fraction: null });
      const g = await api().scanFolder(root); if (!g.ok) continue;
      for (const grp of g.v) { const id = this.createLocal(grp.name); const n = await this.addLocalFiles(grp.files, id); if (!n) { this.playlists = this.playlists.filter((p) => p.id !== id); this.save(); } else { pc++; tc += n; } }
    }
    this.setBusy(null); return { playlists: pc, tracks: tc };
  }

  // ---------- подбор звука ----------
  autoMatchFromLibrary(id) {
    const target = this.playlist(id); if (!target) return 0;
    const missing = target.tracks.filter((t) => !isPlayable(t)); if (!missing.length) return 0;
    const strict = new Map(), relaxed = new Map(), strictL = new Map(), relaxedL = new Map();
    const push = (m, k, t) => (m.get(k) || m.set(k, []).get(k)).push(t);
    for (const p of this.playlists) {
      if (p.id === id) continue;
      for (const t of p.tracks) {
        if (!isPlayable(t)) continue;
        const sk = M.strictKey(t.artist, t.title), rk = M.relaxedKey(t.artist, t.title);
        if (!strict.has(sk) || (!strict.get(sk).localPath && t.localPath)) strict.set(sk, t);
        push(relaxed, rk, t);
        if (t.localPath) { if (!strictL.has(sk)) strictL.set(sk, t); push(relaxedL, rk, t); }
      }
    }
    let n = 0;
    this.mutate(id, (p) => {
      for (const m of missing) {
        const sp = m.source === 'spotify'; const S = sp ? strictL : strict, R = sp ? relaxedL : relaxed;
        let c = S.get(M.strictKey(m.artist, m.title)); if (c && !M.close(m.duration, c.duration, 6)) c = null;
        if (!c) c = R.get(M.relaxedKey(m.artist, m.title))?.find((x) => M.close(m.duration, x.duration, 3));
        if (!c) continue;
        const t = p.tracks.find((x) => x.id === m.id); if (!t) continue;
        if (c.vkAudioId) t.vkAudioId = c.vkAudioId;
        if (c.localPath) { t.localPath = c.localPath; t.isOfflineDownload = c.isOfflineDownload; if (!t.coverPath) t.coverPath = c.coverPath; }
        if (!t.duration) t.duration = c.duration; if (!t.coverURL) t.coverURL = c.coverURL; n++;
      }
    });
    return n;
  }

  async matchFolder(roots, id) {
    const target = this.playlist(id); if (!target) return { matched: 0, total: 0 };
    const missing = target.tracks.filter((t) => !isPlayable(t)); if (!missing.length) return { matched: 0, total: 0 };
    let files = [];
    for (const r of roots) { this.setBusy({ title: `Сканирую «${r.split(/[\\/]/).pop()}»…`, fraction: null }); const g = await api().scanFolder(r); if (g.ok) files.push(...g.v.flatMap((x) => x.files)); }
    const strict = new Map(), relaxed = new Map(), byTitle = new Map(); const push = (m, k, v) => (m.get(k) || m.set(k, []).get(k)).push(v);
    for (let i = 0; i < files.length; i += 25) {
      this.setBusy({ title: `Читаю теги: ${Math.min(i + 25, files.length)} из ${files.length}`, fraction: i / files.length });
      const r = await api().readMetadata(files.slice(i, i + 25)); if (!r.ok) continue;
      for (const m of r.v) { const a = m.artist || '', t = m.title || ''; const info = { path: m.path, seconds: m.duration || 0, meta: m };
        push(strict, M.strictKey(a, t), info); push(relaxed, M.relaxedKey(a, t), info); push(byTitle, M.relaxedTitle(t), info); }
    }
    let matched = 0;
    for (const m of missing) {
      let pick = strict.get(M.strictKey(m.artist, m.title))?.find((f) => M.close(m.duration, f.seconds, 6));
      if (!pick) pick = relaxed.get(M.relaxedKey(m.artist, m.title))?.find((f) => M.close(m.duration, f.seconds, 3));
      if (!pick) { const l = byTitle.get(M.relaxedTitle(m.title)); if (l && l.length === 1 && M.close(m.duration, l[0].seconds, 3) && m.duration > 0) pick = l[0]; }
      if (pick && await this.linkFile(m.id, id, pick.path, pick.meta)) matched++;
    }
    this.setBusy(null); return { matched, total: missing.length };
  }

  // ---------- поиск ----------
  search(query, limit = 120) {
    const q = query.trim().toLowerCase(); if (!q) return [];
    const hits = [];
    for (const p of this.ordered) for (const t of p.tracks) {
      if (t.title.toLowerCase().includes(q) || t.artist.toLowerCase().includes(q)) { hits.push({ track: t, playlistId: p.id, playlistTitle: p.title }); if (hits.length >= limit) return hits; }
    }
    return hits;
  }
}
