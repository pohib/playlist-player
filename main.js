'use strict';
const { app, BrowserWindow, ipcMain, dialog, shell, clipboard, Menu } = require('electron');
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');

const { MediaServer } = require('./main/media-server');
const updater = require('./main/app-updater');
const { VKClient, expandShort } = require('./main/vk');
const yandex = require('./main/yandex');
const spotify = require('./main/spotify');
const files = require('./main/files');
const { UA, AppError } = require('./main/util');

const media = new MediaServer();
let mediaReady = Promise.resolve();
const vk = new VKClient();
const U = (...p) => path.join(app.getPath('userData'), ...p);
let win = null;
let pendingUpdate = null;
let downloadedUpdate = null;
const UPDATE_STATE_FILE = U('update-state.json');
function saveUpdateState() {
  try { fs.mkdirSync(path.dirname(UPDATE_STATE_FILE), { recursive: true }); const tmp = UPDATE_STATE_FILE + '.tmp'; fs.writeFileSync(tmp, JSON.stringify({ pendingUpdate, downloadedUpdate })); fs.renameSync(tmp, UPDATE_STATE_FILE); }
  catch (error) { console.error('[updater] cannot persist state:', error); }
}
function restoreUpdateState() {
  try { const state = JSON.parse(fs.readFileSync(UPDATE_STATE_FILE, 'utf8')); pendingUpdate = state.pendingUpdate || null; downloadedUpdate = state.downloadedUpdate && fs.existsSync(state.downloadedUpdate) ? state.downloadedUpdate : null; if (!downloadedUpdate && state.downloadedUpdate) saveUpdateState(); }
  catch { pendingUpdate = null; downloadedUpdate = null; }
}

const DIRS = { playlists: () => U('Playlists'), cache: () => U('StreamCache'), covers: () => U('covers'), kv: () => U('data') };
const safe = (fn) => async (_e, ...a) => { try { return { ok: true, v: await fn(...a) }; } catch (e) { return { ok: false, error: e instanceof AppError ? e.message : (e?.message || String(e)) }; } };
const handle = (ch, fn) => ipcMain.handle(ch, safe(fn));

// ---------- KV (library / prefs / eq / history) ----------
handle('kv:get', (name) => {
  if (!/^[a-z0-9_-]+$/i.test(name)) throw new Error('bad key');
  try { return JSON.parse(fs.readFileSync(path.join(DIRS.kv(), name + '.json'), 'utf8')); } catch { return null; }
});
handle('kv:set', (name, value) => {
  if (!/^[a-z0-9_-]+$/i.test(name)) throw new Error('bad key');
  fs.mkdirSync(DIRS.kv(), { recursive: true });
  const f = path.join(DIRS.kv(), name + '.json'), tmp = f + '.tmp';
  fs.writeFileSync(tmp, JSON.stringify(value)); fs.renameSync(tmp, f);
  return true;
});

// ---------- VK ----------
handle('vk:playlist', (r) => vk.fetchPlaylist(r));
handle('vk:profile', (r) => vk.fetchProfile(r));
handle('vk:track', (r) => vk.fetchTrack(r));
handle('vk:expand', (u) => expandShort(u));

// ---------- Yandex ----------
handle('ym:status', () => ({ connected: !!yandex.creds.token }));
handle('ym:login', () => yandex.signIn((code, url) => win?.webContents.send('ym:code', { code, url })));
handle('ym:cancel', () => yandex.cancelLogin());
handle('ym:logout', () => { yandex.creds.clear(); return true; });
handle('ym:account', () => yandex.fetchAccountPlaylists());
handle('ym:playlist', (r) => yandex.fetchPlaylist(r));
handle('ym:track', (r) => yandex.fetchTrack(r));

// ---------- Spotify ----------
handle('sp:status', () => ({ connected: !!spotify.creds.access, clientId: spotify.creds.clientId, redirect: spotify.REDIRECT }));
handle('sp:client', (id) => { spotify.creds.clientId = id; return true; });
handle('sp:login', () => spotify.signIn((u) => shell.openExternal(u)));
handle('sp:logout', () => { spotify.creds.clear(); return true; });
handle('sp:account', () => spotify.accountPlaylists());
handle('sp:playlist', (r) => spotify.fetchPlaylist(r));
handle('sp:saved', () => spotify.savedTracks());

// ---------- Audio: resolve / download ----------
const vkKey = (id) => id.split('_').slice(0, 2).join('_');

/** Источник аудио для трека: { url, headers, hls } — прямой поток VK/Яндекса. */
async function remoteSource(track) {
  if (track.vkAudioId) {
    const info = await vk.streamInfo(track.vkAudioId);
    return { url: info.url, headers: { 'User-Agent': UA, Referer: 'https://vk.ru/' }, hls: info.format !== 'mp3' };
  }
  if (track.source === 'yandex' && track.ymId) return yandex.audioURL(track.ymId);
  throw new AppError('Для трека нет доступного источника аудио.');
}

handle('audio:resolve', async (track) => {
  await mediaReady;
  if (track.localPath && fs.existsSync(track.localPath)) return { url: media.fileURL(track.localPath), local: true };
  const key = track.vkAudioId ? 'vk_' + vkKey(track.vkAudioId) : 'ym_' + track.ymId;
  fs.mkdirSync(DIRS.cache(), { recursive: true });
  for (const ext of ['aac', 'mp3']) { const c = path.join(DIRS.cache(), `${key}.${ext}`); if (fs.existsSync(c)) return { url: media.fileURL(c) }; }
  const src = await remoteSource(track);
  if (!src.hls && !src.url.toLowerCase().includes('.m3u8')) return { url: media.remoteURL(src.url, src.headers) };
  const out = await files.fetchAudioFile(src, path.join(DIRS.cache(), key));
  files.trimDir(DIRS.cache(), 40);
  return { url: media.fileURL(out) };
});

const jobs = new Map();
handle('audio:download', async ({ track, playlistId, jobId }) => {
  const ctl = new AbortController();
  if (jobId) jobs.set(jobId, ctl);
  try {
    const src = await remoteSource(track);
    const dest = path.join(DIRS.playlists(), playlistId, track.id);
    const out = await files.fetchAudioFile(src, dest, { signal: ctl.signal });
    let coverPath = null;
    if (typeof track.coverURL === 'string' && track.coverURL.startsWith('https://')) {
      try { coverPath = await files.fetchImageFile(track.coverURL, dest + '-cover', { Referer: 'https://vk.ru/' }, ctl.signal); } catch {}
    }
    return { path: out, coverPath };
  } finally { if (jobId) jobs.delete(jobId); }
});
handle('audio:cancel', (jobId) => { jobs.get(jobId)?.abort(); return true; });

// ---------- Files ----------
const inside = (p, root) => { const r = path.relative(root, path.resolve(p)); return r && !r.startsWith('..') && !path.isAbsolute(r); };
handle('fs:remove', (paths) => {
  let n = 0;
  for (const p of paths) if (inside(p, DIRS.playlists()) || inside(p, DIRS.covers())) { try { fs.rmSync(p, { force: true }); n++; } catch {} }
  return n;
});
handle('fs:transfer', ({ src, playlistId, move }) => {
  if (!fs.existsSync(src)) return null;
  const dest = path.join(DIRS.playlists(), playlistId, crypto.randomUUID() + path.extname(src));
  fs.mkdirSync(path.dirname(dest), { recursive: true });
  if (move && inside(src, DIRS.playlists())) fs.renameSync(src, dest); else fs.copyFileSync(src, dest);
  return dest;
});
handle('fs:rmdir', (playlistId) => { if (/^[\w-]+$/.test(playlistId)) fs.rmSync(path.join(DIRS.playlists(), playlistId), { recursive: true, force: true }); return true; });
handle('fs:isdir', (p) => { try { return fs.statSync(p).isDirectory(); } catch { return false; } });
handle('fs:exists', (p) => fs.existsSync(p));
handle('fs:url', async (p) => { await mediaReady; return media.fileURL(p); });
handle('fs:scan', (root) => files.scanFolder(root));
handle('fs:meta', (paths) => files.readMetadata(paths, DIRS.covers()));
handle('dialog:files', async () => (await dialog.showOpenDialog(win, { properties: ['openFile', 'multiSelections'],
  filters: [{ name: 'Аудио', extensions: [...files.AUDIO_EXT] }] })).filePaths);
handle('dialog:folders', async () => (await dialog.showOpenDialog(win, { properties: ['openDirectory', 'multiSelections'] })).filePaths);
handle('dialog:image', async () => {
  const r = await dialog.showOpenDialog(win, { properties: ['openFile'], filters: [{ name: 'Изображения', extensions: ['jpg', 'jpeg', 'png', 'webp', 'gif'] }] });
  if (r.canceled || !r.filePaths[0]) return null;
  fs.mkdirSync(DIRS.covers(), { recursive: true });
  const dest = path.join(DIRS.covers(), crypto.randomUUID() + path.extname(r.filePaths[0]).toLowerCase());
  fs.copyFileSync(r.filePaths[0], dest);
  return dest;
});

// ---------- App updates ----------
handle('app:update:status', () => {
  if (downloadedUpdate && !fs.existsSync(downloadedUpdate)) downloadedUpdate = null;
  return { pendingUpdate, ready: Boolean(downloadedUpdate && pendingUpdate), version: pendingUpdate?.latestVersion || null };
});
handle('app:update:check', async () => {
  pendingUpdate = await updater.checkForUpdate(app.getVersion()); downloadedUpdate = null; saveUpdateState(); return pendingUpdate;
});
handle('app:update:download', async () => {
  if (!pendingUpdate?.hasUpdate) throw new Error('Сначала проверьте наличие обновлений.');
  downloadedUpdate = await updater.downloadUpdate(pendingUpdate, app.getPath('temp'), (progress) => { if (win && !win.isDestroyed()) win.webContents.send('app:update:progress', progress); });
  saveUpdateState(); return { ready: true, version: pendingUpdate.latestVersion };
});
handle('app:update:install', async () => {
  if (!downloadedUpdate || !pendingUpdate) throw new Error('Сначала скачайте обновление.');
  return updater.launchUpdate(downloadedUpdate, pendingUpdate.portable, () => app.exit(0));
});

// ---------- Misc ----------
handle('shell:open', (u) => { if (/^https?:\/\//i.test(u)) shell.openExternal(u); return true; });
handle('clipboard:read', () => clipboard.readText());
handle('clipboard:write', (t) => { clipboard.writeText(String(t)); return true; });
handle('app:info', () => ({ version: app.getVersion(), dataPath: app.getPath('userData'), port: media.port, platform: process.platform }));
handle('window:theme', (color) => {
  if (process.platform !== 'win32' || !win || win.isDestroyed()) return false;
  if (typeof color !== 'string' || !/^#[0-9a-f]{6}$/i.test(color)) throw new Error('Недопустимый цвет системной панели.');
  win.setTitleBarOverlay({ color, symbolColor: '#ffffff', height: 44 });
  return true;
});
// ---------- Window ----------
function createWindow() {
  const mac = process.platform === 'darwin';
  win = new BrowserWindow({
    width: 1240, height: 820, minWidth: 820, minHeight: 600,
    backgroundColor: '#0a0a17', title: 'Playlist Player', show: false, icon: path.join(__dirname, 'renderer', 'assets', 'icon.png'),
    titleBarStyle: 'hidden',
    // Native Windows caption buttons stay in the OS hit-test layer above renderer overlays.
    ...(process.platform === 'win32' ? { titleBarOverlay: { color: '#0a0a17', symbolColor: '#ffffff', height: 44 } } : {}),
    ...(mac ? { trafficLightPosition: { x: 16, y: 18 } } : {}),
    webPreferences: { preload: path.join(__dirname, 'preload.js'), contextIsolation: true, nodeIntegration: false, sandbox: false, backgroundThrottling: false, autoplayPolicy: 'no-user-gesture-required' },
  });
  win.once('ready-to-show', () => win.show());
  // DevTools доступны в установленной сборке: Ctrl+Shift+I или F12.
  win.webContents.on('before-input-event', (event, input) => {
    const key = String(input.key || '').toLowerCase();
    const openDevTools = key === 'f12' || (key === 'i' && input.control && input.shift);
    if (openDevTools && input.type === 'keyDown') {
      event.preventDefault();
      if (win && !win.isDestroyed()) win.webContents.openDevTools({ mode: 'detach' });
    }
  });
  win.webContents.on('console-message', (_event, details) => {
    if (details.level >= 2) {
      console.error(`[renderer console] ${details.message} (${details.sourceId || 'unknown'}:${details.lineNumber || '?'})`);
    }
  });
  win.webContents.on('render-process-gone', (_event, details) => {
    console.error('[renderer process gone]', details);
  });
  win.webContents.on('did-fail-load', (_event, errorCode, errorDescription, validatedURL, isMainFrame) => {
    if (isMainFrame) console.error('[renderer load failed]', { errorCode, errorDescription, validatedURL });
  });
  win.webContents.setWindowOpenHandler(({ url }) => { if (/^https?:/i.test(url)) shell.openExternal(url); return { action: 'deny' }; });
  win.webContents.on('will-navigate', (e, url) => { if (!url.startsWith('file://')) e.preventDefault(); });
  win.loadFile(path.join(__dirname, 'renderer', 'index.html')).catch((error) => {
    console.error('[renderer] failed to load index.html:', error);
  });
  win.on('closed', () => { win = null; });
}

if (!app.requestSingleInstanceLock()) app.quit();
else {
  app.on('second-instance', () => { if (win) { if (win.isMinimized()) win.restore(); win.focus(); } });
  app.whenReady().then(() => {
    // Повторная очистка при следующем старте убирает файлы, которые Windows
    // могла удерживать во время установки/завершения предыдущего процесса.
    updater.cleanupUpdateFiles(app.getPath('temp'), process.execPath);
    restoreUpdateState();
    if (process.platform === 'darwin') Menu.setApplicationMenu(Menu.buildFromTemplate([{ role: 'appMenu' }, { role: 'editMenu' }, { role: 'windowMenu' }]));
    else Menu.setApplicationMenu(null);

    // Показываем окно сразу: запуск локального HTTP-сервера не должен блокировать
    // создание BrowserWindow и оставлять пользователю пустой экран.
    createWindow();
    app.on('activate', () => { if (!BrowserWindow.getAllWindows().length) createWindow(); });

    mediaReady = media.start();
    mediaReady.catch((error) => {
      console.error('[startup] local media server failed:', error);
      win?.webContents.send('app:media-server-error', error?.message || String(error));
    });
  });
  app.on('window-all-closed', () => { if (process.platform !== 'darwin') app.quit(); });
}
