'use strict';
const { contextBridge, ipcRenderer, webUtils } = require('electron');
const call = (ch) => (...a) => ipcRenderer.invoke(ch, ...a);

contextBridge.exposeInMainWorld('api', {
  platform: process.platform,
  kv: { get: call('kv:get'), set: call('kv:set') },
  vk: { fetchPlaylist: call('vk:playlist'), fetchProfile: call('vk:profile'), fetchTrack: call('vk:track'), expandShort: call('vk:expand') },
  ym: { status: call('ym:status'), login: call('ym:login'), cancelLogin: call('ym:cancel'), logout: call('ym:logout'),
    accountPlaylists: call('ym:account'), fetchPlaylist: call('ym:playlist'), fetchTrack: call('ym:track') },
  sp: { status: call('sp:status'), setClientId: call('sp:client'), login: call('sp:login'), logout: call('sp:logout'),
    accountPlaylists: call('sp:account'), fetchPlaylist: call('sp:playlist'), savedTracks: call('sp:saved') },
  resolve: call('audio:resolve'),
  download: call('audio:download'),
  cancelDownload: call('audio:cancel'),
  removeFiles: call('fs:remove'),
  pickFiles: call('dialog:files'),
  pickFolders: call('dialog:folders'),
  pickImage: call('dialog:image'),
  scanFolder: call('fs:scan'),
  readMetadata: call('fs:meta'),
  fileURL: call('fs:url'),
  fileExists: call('fs:exists'),
  isDir: call('fs:isdir'),
  pathForFile: (f) => { try { return webUtils.getPathForFile(f); } catch { return ''; } },
  transferFile: call('fs:transfer'),
  removePlaylistDir: call('fs:rmdir'),
  openExternal: call('shell:open'),
  readClipboard: call('clipboard:read'),
  writeClipboard: call('clipboard:write'),
  appInfo: call('app:info'),
  updates: { check: call('app:update:check'), download: call('app:update:download'), install: call('app:update:install') },
  on: (ch, fn) => { const h = (_e, ...a) => fn(...a); ipcRenderer.on(ch, h); return () => ipcRenderer.removeListener(ch, h); },
});
