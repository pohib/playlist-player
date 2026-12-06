'use strict';
const UA = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36';

class AppError extends Error {}

function formEncode(obj) {
  return Object.entries(obj).map(([k, v]) => `${encodeURIComponent(k)}=${encodeURIComponent(v)}`).join('&');
}

async function fetchT(url, opts = {}, timeoutMs = 30000) {
  const ctrl = new AbortController();
  const t = setTimeout(() => ctrl.abort(), timeoutMs);
  try { return await fetch(url, { ...opts, signal: opts.signal || ctrl.signal }); }
  finally { clearTimeout(t); }
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const int = (v) => { if (typeof v === 'number') return Math.trunc(v); if (typeof v === 'string' && /^-?\d+$/.test(v.trim())) return parseInt(v, 10); return null; };
const str = (v) => (typeof v === 'string' ? v : typeof v === 'number' ? String(v) : '');

module.exports = { UA, AppError, formEncode, fetchT, sleep, int, str };
