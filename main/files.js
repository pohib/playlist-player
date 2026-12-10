'use strict';
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');
const { Readable } = require('stream');
const { net } = require('electron');
const { pipeline } = require('stream/promises');
const { UA, AppError, fetchT } = require('./util');
const { hlsToFile } = require('./hls');

const AUDIO_EXT = new Set(['mp3', 'm4a', 'aac', 'wav', 'aif', 'aiff', 'flac', 'alac', 'ogg', 'opus']);

function scanFolder(root) {
  const groups = new Map();
  const walk = (dir) => {
    let entries; try { entries = fs.readdirSync(dir, { withFileTypes: true }); } catch { return; }
    for (const e of entries) {
      if (e.name.startsWith('.')) continue;
      const p = path.join(dir, e.name);
      if (e.isDirectory()) walk(p);
      else if (AUDIO_EXT.has(path.extname(e.name).slice(1).toLowerCase())) { (groups.get(dir) || groups.set(dir, []).get(dir)).push(p); }
    }
  };
  walk(root);
  const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });
  return [...groups.keys()].sort().map((k) => ({ name: path.basename(k), files: groups.get(k).sort((a, b) => collator.compare(path.basename(a), path.basename(b))) }));
}

let mmPromise = null;
const loadMM = () => (mmPromise ||= import('music-metadata').catch(() => null));

function fromFilename(p) {
  const name = path.basename(p, path.extname(p));
  const parts = name.split(' - ');
  return parts.length >= 2 ? { artist: parts[0].trim(), title: parts.slice(1).join(' - ').trim() } : { artist: '', title: name };
}

async function readMetadata(files, coversDir) {
  const mm = await loadMM();
  fs.mkdirSync(coversDir, { recursive: true });
  const out = [];
  for (const p of files) {
    const r = { path: p, title: null, artist: null, duration: 0, coverPath: null };
    if (mm) {
      try {
        const m = await mm.parseFile(p, { duration: true, skipPostHeaders: true });
        r.title = m.common.title?.trim() || null; r.artist = m.common.artist?.trim() || null;
        r.duration = Math.round(m.format.duration || 0);
        const pic = m.common.picture?.[0];
        if (pic) {
          const ext = /png/.test(pic.format) ? 'png' : 'jpg';
          const f = path.join(coversDir, crypto.createHash('sha1').update(pic.data).digest('hex') + '.' + ext);
          if (!fs.existsSync(f)) fs.writeFileSync(f, pic.data);
          r.coverPath = f;
        }
      } catch {}
    }
    if (!r.title || !r.artist) { const g = fromFilename(p); if (!r.title) r.title = g.title; if (!r.artist && g.artist) r.artist = g.artist; }
    out.push(r);
  }
  return out;
}

async function downloadToFile(url, headers, dest, signal) {
  fs.mkdirSync(path.dirname(dest), { recursive: true });
  const r = await net.fetch(url, { headers: { 'User-Agent': UA, ...headers }, signal, redirect: 'follow' });
  if (!r.ok || !r.body) throw new AppError(`Не удалось скачать трек (HTTP ${r.status}).`);
  const ct = r.headers.get('content-type') || '';
  if (/text|html|json/.test(ct)) throw new AppError('Источник не отдал аудиофайл.');
  const tmp = dest + '.part';
  await pipeline(Readable.fromWeb(r.body), fs.createWriteStream(tmp));
  if (fs.statSync(tmp).size < 4096) { fs.rmSync(tmp, { force: true }); throw new AppError('Источник не отдал совместимый аудиофайл: офлайн недоступно.'); }
  fs.renameSync(tmp, dest);
  return dest;
}

/** Любой источник (прямая ссылка или HLS) -> файл destNoExt.ext. */
async function fetchAudioFile({ url, headers, hls }, destNoExt, opts = {}) {
  if (hls || url.toLowerCase().includes('.m3u8')) return hlsToFile(url, headers, destNoExt, opts);
  return downloadToFile(url, headers, destNoExt + '.mp3', opts.signal);
}

async function fetchImageFile(url, destNoExt, headers = {}, signal) {
  let parsed;
  try { parsed = new URL(url); } catch { throw new AppError('Некорректная ссылка на обложку.'); }
  if (parsed.protocol !== 'https:') throw new AppError('Обложка должна загружаться по HTTPS.');
  const r = await net.fetch(parsed.href, { headers: { 'User-Agent': UA, ...headers }, signal, redirect: 'follow' });
  if (!r.ok || !r.body) throw new AppError(`Не удалось скачать обложку (HTTP ${r.status}).`);
  const type = (r.headers.get('content-type') || '').split(';')[0].trim().toLowerCase();
  const extensions = { 'image/jpeg': 'jpg', 'image/png': 'png', 'image/webp': 'webp', 'image/avif': 'avif', 'image/gif': 'gif' };
  const ext = extensions[type];
  if (!ext) throw new AppError('Источник не вернул изображение обложки.');
  const length = Number(r.headers.get('content-length') || 0);
  if (length > 12 * 1024 * 1024) throw new AppError('Обложка превышает допустимый размер.');
  const bytes = Buffer.from(await r.arrayBuffer());
  if (!bytes.length || bytes.length > 12 * 1024 * 1024) throw new AppError('Не удалось сохранить обложку.');
  const dest = destNoExt + '.' + ext;
  fs.mkdirSync(path.dirname(dest), { recursive: true });
  fs.writeFileSync(dest, bytes);
  return dest;
}

function trimDir(dir, max) {
  try {
    const files = fs.readdirSync(dir).map((n) => ({ n, t: fs.statSync(path.join(dir, n)).mtimeMs })).sort((a, b) => b.t - a.t);
    for (const f of files.slice(max)) fs.rmSync(path.join(dir, f.n), { force: true });
  } catch {}
}

module.exports = { scanFolder, readMetadata, fetchAudioFile, fetchImageFile, trimDir, AUDIO_EXT };
