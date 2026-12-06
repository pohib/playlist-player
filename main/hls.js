'use strict';
// HLS (m3u8, TS-сегменты, AES-128) -> «сырой» аудиопоток (ADTS AAC / MP3).
// Chromium не играет HLS, а MediaElementSource для эквалайзера требует обычного файла.
const crypto = require('crypto');
const fs = require('fs');
const path = require('path');
const { fetchT, AppError } = require('./util');

function parseAttrs(s) {
  const out = {};
  const re = /([A-Z0-9-]+)=("([^"]*)"|[^,]*)/g;
  let m;
  while ((m = re.exec(s))) out[m[1]] = m[3] !== undefined ? m[3] : m[2];
  return out;
}

function parseMedia(text, base) {
  const lines = text.split(/\r?\n/);
  let seq = 0, key = null, segs = [], dur = 0;
  for (let i = 0; i < lines.length; i++) {
    const l = lines[i].trim();
    if (l.startsWith('#EXT-X-MEDIA-SEQUENCE:')) seq = parseInt(l.split(':')[1], 10) || 0;
    else if (l.startsWith('#EXT-X-KEY:')) {
      const a = parseAttrs(l.slice(11));
      key = a.METHOD === 'NONE' ? null : { method: a.METHOD, uri: a.URI ? new URL(a.URI, base).href : null, iv: a.IV || null };
    } else if (l.startsWith('#EXTINF:')) dur += parseFloat(l.slice(8)) || 0;
    else if (l && !l.startsWith('#')) {
      segs.push({ url: new URL(l, base).href, key, seq: seq + segs.length });
    }
  }
  return { segs, duration: dur };
}

async function getText(url, headers) {
  const r = await fetchT(url, { headers });
  if (!r.ok) throw new AppError(`HLS: HTTP ${r.status}`);
  return r.text();
}

async function loadPlaylist(url, headers) {
  let text = await getText(url, headers);
  if (text.includes('#EXT-X-STREAM-INF')) {
    const lines = text.split(/\r?\n/);
    let best = null, bw = -1;
    for (let i = 0; i < lines.length; i++) {
      if (lines[i].startsWith('#EXT-X-STREAM-INF:')) {
        const b = parseInt(parseAttrs(lines[i].slice(18)).BANDWIDTH || '0', 10);
        const next = lines.slice(i + 1).find((x) => x.trim() && !x.startsWith('#'));
        if (next && b > bw) { bw = b; best = new URL(next.trim(), url).href; }
      }
    }
    if (!best) throw new AppError('HLS: пустой мастер-плейлист.');
    url = best;
    text = await getText(url, headers);
  }
  return parseMedia(text, url);
}

class TSDemuxer {
  constructor() { this.pmtPid = -1; this.audioPid = -1; this.audioType = 0; this.out = []; this.started = false; }
  push(buf) {
    for (let i = 0; i + 188 <= buf.length; i += 188) {
      if (buf[i] !== 0x47) { const n = buf.indexOf(0x47, i + 1); if (n < 0) break; i = n - 188; continue; }
      const pid = ((buf[i + 1] & 0x1f) << 8) | buf[i + 2];
      const pusi = (buf[i + 1] & 0x40) !== 0;
      const afc = (buf[i + 3] >> 4) & 3;
      let off = i + 4;
      if (afc & 2) off += 1 + buf[i + 4];
      if (!(afc & 1) || off >= i + 188) continue;
      const pl = buf.subarray(off, i + 188);
      if (pid === 0 && pusi && this.pmtPid < 0) {
        const s = pl.subarray(1 + pl[0]);
        if (s.length >= 12 && ((s[10] & 0x1f) << 8 | s[11]) > 0) this.pmtPid = ((s[10] & 0x1f) << 8) | s[11];
      } else if (pid === this.pmtPid && pusi && this.audioPid < 0) {
        const s = pl.subarray(1 + pl[0]);
        const secLen = ((s[1] & 0xf) << 8) | s[2];
        const pil = ((s[10] & 0xf) << 8) | s[11];
        let p = 12 + pil; const end = Math.min(3 + secLen - 4, s.length);
        while (p + 5 <= end) {
          const type = s[p], epid = ((s[p + 1] & 0x1f) << 8) | s[p + 2], info = ((s[p + 3] & 0xf) << 8) | s[p + 4];
          if (type === 0x0f || type === 0x03 || type === 0x04) { this.audioPid = epid; this.audioType = type; break; }
          p += 5 + info;
        }
      } else if (pid === this.audioPid) {
        if (pusi) {
          if (pl[0] === 0 && pl[1] === 0 && pl[2] === 1) { this.started = true; this.out.push(pl.subarray(9 + pl[8])); }
          else this.started = false;
        } else if (this.started) this.out.push(pl);
      }
    }
  }
  result() { return { data: Buffer.concat(this.out), ext: this.audioType === 0x0f ? 'aac' : 'mp3' }; }
}

async function mapLimit(items, n, fn) {
  const res = new Array(items.length); let i = 0;
  await Promise.all(Array.from({ length: Math.min(n, items.length) }, async () => {
    while (i < items.length) { const k = i++; res[k] = await fn(items[k], k); }
  }));
  return res;
}

/** Скачивает HLS в файл destNoExt.(aac|mp3); возвращает итоговый путь. */
async function hlsToFile(url, headers, destNoExt, { signal, onProgress } = {}) {
  const { segs } = await loadPlaylist(url, headers);
  if (!segs.length) throw new AppError('HLS: нет сегментов.');
  const keys = new Map();
  const getKey = async (uri) => {
    if (!keys.has(uri)) keys.set(uri, (async () => { const r = await fetchT(uri, { headers }); if (!r.ok) throw new AppError('HLS: не удалось получить ключ.'); return Buffer.from(await r.arrayBuffer()); })());
    return keys.get(uri);
  };
  let done = 0;
  const parts = await mapLimit(segs, 4, async (s) => {
    if (signal?.aborted) throw new AppError('Отменено');
    const r = await fetchT(s.url, { headers, signal }, 60000);
    if (!r.ok) throw new AppError(`HLS: сегмент HTTP ${r.status}`);
    let data = Buffer.from(await r.arrayBuffer());
    if (s.key && s.key.method === 'AES-128' && s.key.uri) {
      const key = await getKey(s.key.uri);
      let iv;
      if (s.key.iv) iv = Buffer.from(s.key.iv.replace(/^0x/i, '').padStart(32, '0'), 'hex');
      else { iv = Buffer.alloc(16); iv.writeUInt32BE(s.seq >>> 0, 12); }
      const d = crypto.createDecipheriv('aes-128-cbc', key, iv);
      data = Buffer.concat([d.update(data), d.final()]);
    }
    onProgress?.(++done / segs.length);
    return data;
  });
  const dm = new TSDemuxer();
  for (const p of parts) dm.push(p);
  const { data, ext } = dm.result();
  if (data.length < 1024) throw new AppError('HLS: не удалось извлечь аудио из потока.');
  const dest = `${destNoExt}.${ext}`;
  fs.mkdirSync(path.dirname(dest), { recursive: true });
  fs.writeFileSync(dest, data);
  return dest;
}

module.exports = { hlsToFile, TSDemuxer, parseMedia, loadPlaylist };
