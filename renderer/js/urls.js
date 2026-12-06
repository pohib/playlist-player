// Порт VKURL / YandexURL: разбор ссылок
const isVKHost = (h) => h === 'vk.com' || h.endsWith('.vk.com') || h === 'vk.ru' || h.endsWith('.vk.ru');

function normalizeVK(raw) {
  const parts = raw.split(/\s+/).filter(Boolean);
  let t = parts.find((p) => p.toLowerCase().includes('vk.')) ?? raw.trim();
  t = t.replace(/^[<>"'«»()]+|[<>"'«»()]+$/g, '');
  if (!/^http/i.test(t)) t = 'https://' + t;
  return t;
}
function parseURL(t) { try { return new URL(t); } catch { return null; } }

function match(patterns, raw) {
  const text = normalizeVK(raw); const u = parseURL(text);
  if (!u || !isVKHost(u.hostname.toLowerCase())) return null;
  let decoded = text; try { decoded = decodeURIComponent(text); } catch {}
  for (const p of patterns) {
    const m = p.exec(decoded); if (!m || !m[1] || !m[2]) continue;
    const q = ['access_hash', 'access_key', 'key'].map((k) => u.searchParams.get(k)).find(Boolean);
    return { owner: m[1], id: m[2], key: m[3] || q || null };
  }
  return null;
}

export const VKURL = {
  parsePlaylist: (raw) => match([/music\/playlist\/(-?\d+)_(\d+)(?:_([A-Za-z0-9]+))?/, /audio(-\d+)_(\d+)_([A-Fa-f0-9]{16,})/,
    /playlist\/(-?\d+)_(\d+)(?:_([A-Za-z0-9]+))?/, /audio_playlist(-?\d+)_(\d+)(?:[/_]([A-Za-z0-9]+))?/], raw),
  parseTrack: (raw) => match([/track\/(-?\d+)_(\d+)(?:_([A-Za-z0-9]+))?/, /audio(-?\d+)_(\d+)(?:_([A-Za-z0-9]+))?/], raw),
  parseProfile(raw) {
    const u = parseURL(normalizeVK(raw));
    if (!u || !isVKHost(u.hostname.toLowerCase())) return null;
    const slug = u.pathname.split('/').filter(Boolean)[0];
    if (!slug || slug.length > 64 || !/^[A-Za-z0-9_.-]+$/.test(slug)) return null;
    const reserved = ['audio', 'audio_playlist', 'track', 'video', 'photo', 'wall', 'feed', 'im', 'settings', 'groups', 'clips', 'market', 'music'];
    return reserved.includes(slug.toLowerCase()) ? null : slug;
  },
  canonicalPlaylist: (r) => `https://m.vk.ru/audio_playlist${r.owner}_${r.id}` + (r.key ? `/${r.key}` : ''),
  isShort(raw) { const u = parseURL(normalizeVK(raw)); return !!u && ['vk.cc', 'vk.link'].includes(u.hostname.toLowerCase()); },
};

export const YandexURL = {
  parse(raw) {
    let text = raw.trim();
    const m = /(https?:\/\/)?music\.yandex\.[a-z]+\/\S+/i.exec(text); if (m) text = m[0];
    text = text.replace(/^[.,;)>"']+|[.,;)>"']+$/g, '');
    if (!/^http/i.test(text)) text = 'https://' + text;
    const u = parseURL(text);
    if (!u || !u.hostname.toLowerCase().startsWith('music.yandex.')) return null;
    const p = u.pathname.split('/').filter(Boolean);
    if (p.length >= 4 && p[0] === 'users' && p[2] === 'playlists' && /^\d+$/.test(p[3])) return { type: 'userPlaylist', owner: p[1], kind: p[3] };
    if (p.length >= 2 && p[0] === 'playlists') return { type: 'uuidPlaylist', uuid: p[1] };
    if (p.length >= 4 && p[0] === 'album' && p[2] === 'track' && /^\d+$/.test(p[3])) return { type: 'track', id: p[3], albumId: /^\d+$/.test(p[1]) ? p[1] : null };
    if (p.length >= 2 && p[0] === 'track' && /^\d+$/.test(p[1])) return { type: 'track', id: p[1], albumId: null };
    return null;
  },
  isPlaylist(raw) { const k = this.parse(raw); return !!k && k.type !== 'track'; },
  isTrack(raw) { return this.parse(raw)?.type === 'track'; },
  playlistKey(raw) {
    const k = this.parse(raw); if (!k) return null;
    if (k.type === 'userPlaylist') return `ym:${k.owner.toLowerCase()}/${k.kind}`;
    if (k.type === 'uuidPlaylist') return `ym:${k.uuid.toLowerCase()}`;
    return null;
  },
};
