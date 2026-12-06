'use strict';
// Локальный HTTP-сервер на 127.0.0.1: отдаёт файлы и проксирует удалённые потоки
// с нужными заголовками (Referer/User-Agent) и CORS — иначе Web Audio (эквалайзер, спектр)
// получает тишину от кросс-доменного <audio>.
const http = require('http');
const fs = require('fs');
const crypto = require('crypto');
const { Readable } = require('stream');

const MIME = { mp3: 'audio/mpeg', m4a: 'audio/mp4', aac: 'audio/aac', wav: 'audio/wav', flac: 'audio/flac',
  aif: 'audio/aiff', aiff: 'audio/aiff', ogg: 'audio/ogg', opus: 'audio/ogg', jpg: 'image/jpeg', jpeg: 'image/jpeg',
  png: 'image/png', webp: 'image/webp', gif: 'image/gif' };

class MediaServer {
  constructor() { this.secret = crypto.randomBytes(12).toString('hex'); this.tokens = new Map(); this.port = 0; }

  start() {
    return new Promise((resolve, reject) => {
      this.server = http.createServer((q, r) => this.handle(q, r).catch(() => { try { r.statusCode = 500; r.end(); } catch {} }));
      this.server.on('error', reject);
      this.server.listen(0, '127.0.0.1', () => { this.port = this.server.address().port; resolve(this.port); });
    });
  }

  fileURL(p) { return `http://127.0.0.1:${this.port}/f/${this.secret}/${Buffer.from(p).toString('base64url')}`; }

  remoteURL(url, headers = {}) {
    const t = crypto.randomBytes(9).toString('hex');
    this.tokens.set(t, { url, headers });
    if (this.tokens.size > 400) this.tokens.delete(this.tokens.keys().next().value);
    return `http://127.0.0.1:${this.port}/r/${this.secret}/${t}`;
  }

  cors(r) {
    r.setHeader('Access-Control-Allow-Origin', '*');
    r.setHeader('Access-Control-Allow-Headers', 'Range');
    r.setHeader('Access-Control-Expose-Headers', 'Content-Range, Content-Length, Accept-Ranges');
  }

  async handle(q, r) {
    this.cors(r);
    if (q.method === 'OPTIONS') { r.statusCode = 204; return r.end(); }
    const [, kind, secret, rest] = q.url.split('?')[0].split('/');
    if (secret !== this.secret || !rest) { r.statusCode = 403; return r.end(); }
    if (kind === 'f') return this.serveFile(q, r, Buffer.from(rest, 'base64url').toString());
    if (kind === 'r') return this.serveRemote(q, r, this.tokens.get(rest));
    r.statusCode = 404; r.end();
  }

  serveFile(q, r, p) {
    let st;
    try { st = fs.statSync(p); } catch { r.statusCode = 404; return r.end(); }
    const ext = p.split('.').pop().toLowerCase();
    r.setHeader('Content-Type', MIME[ext] || 'application/octet-stream');
    r.setHeader('Accept-Ranges', 'bytes');
    let start = 0, end = st.size - 1;
    const m = /bytes=(\d*)-(\d*)/.exec(q.headers.range || '');
    if (m) {
      if (m[1] !== '') { start = parseInt(m[1], 10); if (m[2] !== '') end = Math.min(end, parseInt(m[2], 10)); }
      else if (m[2] !== '') start = Math.max(0, st.size - parseInt(m[2], 10));
      if (start > end || start >= st.size) { r.statusCode = 416; r.setHeader('Content-Range', `bytes */${st.size}`); return r.end(); }
      r.statusCode = 206; r.setHeader('Content-Range', `bytes ${start}-${end}/${st.size}`);
    }
    r.setHeader('Content-Length', end - start + 1);
    if (q.method === 'HEAD') return r.end();
    const s = fs.createReadStream(p, { start, end });
    s.on('error', () => r.destroy());
    r.on('close', () => s.destroy());
    s.pipe(r);
  }

  async serveRemote(q, r, entry) {
    if (!entry) { r.statusCode = 404; return r.end(); }
    const ctrl = new AbortController();
    r.on('close', () => ctrl.abort());
    const headers = { ...entry.headers };
    if (q.headers.range) headers.Range = q.headers.range;
    let up;
    try { up = await fetch(entry.url, { headers, signal: ctrl.signal }); } catch { r.statusCode = 502; return r.end(); }
    r.statusCode = up.status;
    for (const h of ['content-type', 'content-length', 'content-range', 'accept-ranges']) {
      const v = up.headers.get(h); if (v) r.setHeader(h, v);
    }
    if (!up.headers.get('accept-ranges')) r.setHeader('Accept-Ranges', 'bytes');
    if (!up.body || q.method === 'HEAD') return r.end();
    const s = Readable.fromWeb(up.body);
    s.on('error', () => r.destroy());
    s.pipe(r);
  }
}
module.exports = { MediaServer };
