// Синхронное построение URL локальных файлов через медиасервер main-процесса
let prefix = null;
export async function initMedia() { const r = await window.api.fileURL(''); if (r.ok) prefix = r.v; }
export function fileUrl(path) {
  if (!path || prefix == null) return null;
  const b = btoa(String.fromCharCode(...new TextEncoder().encode(path))).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
  return prefix + b;
}
export const coverSrc = (t) => (t ? (t.customCoverPath ? fileUrl(t.customCoverPath) : t.coverPath ? fileUrl(t.coverPath) : t.coverURL) || null : null);
