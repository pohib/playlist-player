// Порт DownloadManager: офлайн-загрузка плейлиста (VK / Яндекс) по одному треку
import { emitter, unwrap, uuid } from './util.js';
import { downloadable, isOfflineTrack } from './store.js';

export class DownloadManager {
  constructor(lib) { this.lib = lib; this.ev = emitter(); this.jobs = new Map(); }
  on(e, f) { return this.ev.on(e, f); }
  job(pid) { return this.jobs.get(pid) || null; }
  isActive(pid) { return this.jobs.has(pid); }

  start(pid, trackIds = null) {
    const p = this.lib.playlist(pid); if (!p || this.jobs.has(pid)) return;
    const selected = trackIds ? new Set(trackIds) : null;
    const todo = downloadable(p).filter((t) => !t.localPath && (!selected || selected.has(t.id))).map((t) => t.id);
    if (!todo.length) return;
    this.lastResult = this.lastResult?.pid === pid ? null : this.lastResult;
    const job = { total: todo.length, done: 0, failed: 0, failures: [], current: null, cancelled: false, jobId: null, lastError: null };
    this.jobs.set(pid, job); this.ev.emit('change', pid);
    (async () => {
      for (const id of todo) {
        if (job.cancelled) break;
        const t = this.lib.playlist(pid)?.tracks.find((x) => x.id === id); if (!t) { job.done++; continue; }
        job.current = t; job.jobId = uuid(); this.ev.emit('change', pid);
        try { const r = await unwrap(window.api.download({ track: t, playlistId: pid, jobId: job.jobId })); this.lib.markDownloaded(id, pid, r.path, r.coverPath || null); }
        catch (e) { if (!job.cancelled) {
          const message = (e && e.message) || String(e);
          job.failed++; job.lastError = message;
          job.failures.push({ trackId: id, title: t.title || 'Без названия', artist: t.artist || 'Неизвестный исполнитель', error: message });
        } }
        job.done++; this.ev.emit('change', pid);
      }
      this.lastResult = { pid, failed: job.failed, error: job.lastError, failures: job.failures };
      this.jobs.delete(pid); this.ev.emit('change', pid); this.ev.emit('finish', pid, job);
    })();
  }
  startTrack(pid, trackId) { this.start(pid, [trackId]); }

  cancel(pid) { const j = this.jobs.get(pid); if (j) { j.cancelled = true; if (j.jobId) window.api.cancelDownload(j.jobId); } }

  /** Состояние для панели: сколько скачано / доступно. */
  stats(pid) { const p = this.lib.playlist(pid); if (!p) return { total: 0, saved: 0 }; const d = downloadable(p); return { total: d.length, saved: d.filter((t) => t.localPath).length, offline: p.tracks.filter(isOfflineTrack).length }; }
}
