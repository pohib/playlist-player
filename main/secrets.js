'use strict';
// Токены хранятся зашифрованными через safeStorage (DPAPI / Keychain / libsecret).
const fs = require('fs');
const path = require('path');
const { app, safeStorage } = require('electron');

let cache = null;
const file = () => path.join(app.getPath('userData'), 'secrets.json');
function load() {
  if (cache) return cache;
  try { cache = JSON.parse(fs.readFileSync(file(), 'utf8')); } catch { cache = {}; }
  return cache;
}
function persist() { fs.writeFileSync(file(), JSON.stringify(cache), { mode: 0o600 }); }

function get(key) {
  const v = load()[key];
  if (!v) return null;
  try {
    if (v.enc && safeStorage.isEncryptionAvailable()) return safeStorage.decryptString(Buffer.from(v.d, 'base64'));
    if (!v.enc) return Buffer.from(v.d, 'base64').toString('utf8');
  } catch {}
  return null;
}
function set(key, value) {
  load();
  if (value == null || value === '') { delete cache[key]; persist(); return; }
  if (safeStorage.isEncryptionAvailable()) cache[key] = { enc: true, d: safeStorage.encryptString(value).toString('base64') };
  else cache[key] = { enc: false, d: Buffer.from(value, 'utf8').toString('base64') };
  persist();
}
module.exports = { get, set };
