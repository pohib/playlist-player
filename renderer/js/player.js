// Порт PlayerManager.swift: очередь, воспроизведение через <audio> + Web Audio, таймер сна, история
import { emitter, unwrap } from './util.js';
import { prefs } from './prefs.js';
import { coverSrc } from './media.js';
import { favoriteKey, isPlayable } from './store.js';
import { EqualizerModel, SpectrumModel, LevelMeterModel } from './eq.js';

const HISTORY_KEY = 'player.listeningHistory.v1';
const LISTENING_STATS_KEY = 'player.listeningStats.v1';
const localDayKey = (timestamp) => { const d = new Date(timestamp); return `${d.getFullYear()}-${String(d.getMonth()+1).padStart(2,'0')}-${String(d.getDate()).padStart(2,'0')}`; };
const emptyDayStats = () => ({ trackCount: 0, listeningSeconds: 0 });
const api = () => window.api;

export class Player {
  constructor(library) {
    this.lib = library; this.ev = emitter();
    this.eq = new EqualizerModel(); this.spectrum = new SpectrumModel(); this.preEqSpectrum = new SpectrumModel();
    this.inputLevel = new LevelMeterModel(); this.outputLevel = new LevelMeterModel();
    this.queue = []; this.originalQueue = []; this.position = 0; this.currentTrack = null;
    this.isPlaying = false; this.isLoading = false; this.errorMessage = null;
    this.playbackRate = 1; this.shuffle = false; this.repeatMode = 'off';
    this.sleepAfterTrack = false; this.sleepTimerMinutes = null; this.sleepRemaining = null; this.sleepDeadline = null;
    this.currentTime = 0; this.duration = 0; this.volume = prefs.get('player.volume');
    this.recentlyPlayed = []; this.weeklyListeningSeconds = 0; this.weeklyTrackCount = 0;
    this.intent = false; this.loaded = false; this.failureStreak = 0; this.loadToken = 0;
    this.history = []; this.dailyStats = null; this.recordedTrackId = null; this.lastTick = Date.now(); this.lastHistorySave = 0;

    const a = this.audio = new Audio(); a.crossOrigin = 'anonymous'; a.preload = 'auto'; a.volume = this.volume; a.preservesPitch = true; a.mozPreservesPitch = true; a.webkitPreservesPitch = true;
    a.addEventListener('ended', () => this.trackEnded());
    a.addEventListener('error', () => { if (a.src && this.intent !== null && this.isLoading !== 'resolving') this.playbackFailed(a.error?.message || 'не удалось воспроизвести файл'); });
    a.addEventListener('loadedmetadata', () => { if (Number.isFinite(a.duration) && a.duration > 0) { this.duration = a.duration; if (this.currentTrack && !this.currentTrack.duration) this.lib.setDuration(this.currentTrack.id, a.duration); this.emitState(); } });
    a.addEventListener('playing', () => { this.isPlaying = true; this.isLoading = false; this.emitState(); this.updateSession(); });
    a.addEventListener('pause', () => { if (!a.ended && !this.switching) { this.isPlaying = false; this.emitState(); this.updateSession(); } });
    a.addEventListener('waiting', () => {});
    try { this.history = JSON.parse(localStorage.getItem(HISTORY_KEY)) || []; } catch {}
    try {
      const savedStats = JSON.parse(localStorage.getItem(LISTENING_STATS_KEY));
      if (savedStats && typeof savedStats === 'object' && !Array.isArray(savedStats)) this.dailyStats = savedStats;
    } catch {}
    if (!this.dailyStats) {
      this.dailyStats = {};
      for (const entry of this.history) {
        const key = localDayKey(entry.playedAt || Date.now()), day = this.dailyStats[key] ||= emptyDayStats();
        day.trackCount += 1; day.listeningSeconds += Math.max(0, Number(entry.listenedSeconds) || 0);
      }
      this.persistStats();
    }
    this.refreshSummary();
    this.timer = setInterval(() => this.tick(), 250);
    this.raf = null; this.setupSession();

  }
  on(ev, fn) { return this.ev.on(ev, fn); }
  emitState() { this.ev.emit('state'); }

  // ---------- Web Audio ----------
  ensureGraph() {
    if (this.ctx) { if (this.ctx.state === 'suspended') this.ctx.resume(); return; }
    const ctx = this.ctx = new (window.AudioContext || window.webkitAudioContext)();
    const src = ctx.createMediaElementSource(this.audio);
    const [inp, out] = this.eq.build(ctx);
    // Transparent input analysis before EQ; output analysis measures the processed signal.
    const preAn = ctx.createAnalyser(); preAn.fftSize = 8192; preAn.smoothingTimeConstant = 0; preAn.minDecibels = -110; preAn.maxDecibels = 0;
    const an = ctx.createAnalyser(); an.fftSize = 8192; an.smoothingTimeConstant = 0; an.minDecibels = -110; an.maxDecibels = 0;
    // Short-window analyzers preserve transient timing at 16384/32768 FFT sizes.
    const preFastAn = ctx.createAnalyser(); preFastAn.fftSize = 2048; preFastAn.smoothingTimeConstant = 0; preFastAn.minDecibels = -110; preFastAn.maxDecibels = 0;
    const fastAn = ctx.createAnalyser(); fastAn.fftSize = 2048; fastAn.smoothingTimeConstant = 0; fastAn.minDecibels = -110; fastAn.maxDecibels = 0;
    src.connect(preAn); src.connect(preFastAn); preAn.connect(inp); out.connect(an); out.connect(fastAn); an.connect(ctx.destination);
    const inputMeterSplitter = ctx.createChannelSplitter(2), outputMeterSplitter = ctx.createChannelSplitter(2);
    const makeMeterChannels = (splitter) => [0, 1].map((channel) => {
      const meterAnalyser = ctx.createAnalyser();
      meterAnalyser.fftSize = 8192; meterAnalyser.smoothingTimeConstant = 0;
      splitter.connect(meterAnalyser, channel);
      return meterAnalyser;
    });
    src.connect(inputMeterSplitter); out.connect(outputMeterSplitter);
    this.preEqSpectrum.attach(preAn, ctx.sampleRate, preFastAn);
    this.spectrum.attach(an, ctx.sampleRate, fastAn);
    this.inputLevel.attach(makeMeterChannels(inputMeterSplitter));
    this.outputLevel.attach(makeMeterChannels(outputMeterSplitter));
  }

  // ---------- управление ----------
  play(tracks, startAt) {
    if (!tracks[startAt]) return;
    this.failureStreak = 0; this.originalQueue = tracks;
    if (this.shuffle) { const rest = [...tracks]; const [first] = rest.splice(startAt, 1); shuffleInPlace(rest); this.queue = [first, ...rest]; this.position = 0; }
    else { this.queue = [...tracks]; this.position = startAt; }
    this.startCurrent();
  }
  togglePlay() { if (!this.currentTrack) return; this.isPlaying ? this.pauseNow() : this.resume(); }
  resume() {
    if (!this.currentTrack) return; this.intent = true;
    if (!this.loaded && !this.isLoading) return this.startCurrent();
    this.ensureGraph(); this.audio.play().catch(() => {}); this.isPlaying = true; this.emitState(); this.updateSession();
  }
  pauseNow() { this.intent = false; this.persistHistory(); this.persistStats(); this.refreshSummary(); this.audio.pause(); this.isPlaying = false; this.emitState(); this.updateSession(); }
  next() { this.advance(false); }
  previous() {
    if (!this.queue.length) return;
    if (this.currentTime > 3 || (this.position === 0 && this.repeatMode !== 'all')) this.seek(0);
    else { this.position = this.position > 0 ? this.position - 1 : this.queue.length - 1; this.startCurrent(); }
  }
  previousTrack() {
    if (!this.queue.length) return;
    if (this.position > 0) { this.position--; this.startCurrent(); }
    else if (this.repeatMode === 'all') { this.position = this.queue.length - 1; this.startCurrent(); }
    else this.seek(0);
  }
  seek(s) { const t = Math.max(0, s); try { this.audio.currentTime = t; } catch {} this.currentTime = t; this.ev.emit('time'); }
  setRate(r) { const rate = Number(r); if (!Number.isFinite(rate)) return; this.playbackRate = Math.min(2, Math.max(0.5, rate)); this.audio.preservesPitch = true; this.audio.mozPreservesPitch = true; this.audio.webkitPreservesPitch = true; this.audio.playbackRate = this.playbackRate; this.emitState(); }
  setVolume(v) { this.volume = Math.min(1, Math.max(0, v)); this.audio.volume = this.volume; prefs.set('player.volume', this.volume); this.emitState(); }
  setShuffle(v) { if (this.shuffle === v) return; this.shuffle = v; this.applyShuffle(); this.emitState(); }
  cycleRepeat() { this.repeatMode = { off: 'all', all: 'one', one: 'off' }[this.repeatMode]; this.emitState(); }

  setSleepTimer(minutes) {
    this.sleepAfterTrack = false; this.sleepTimerMinutes = minutes;
    if (minutes) { this.sleepDeadline = Date.now() + minutes * 60000; this.sleepRemaining = minutes * 60; } else { this.sleepDeadline = null; this.sleepRemaining = null; }
    this.emitState();
  }
  sleepAfterCurrentTrack() { this.sleepTimerMinutes = null; this.sleepDeadline = null; this.sleepRemaining = null; this.sleepAfterTrack = true; this.emitState(); }

  // ---------- очередь ----------
  jump(i) { if (!this.queue[i]) return; this.failureStreak = 0; this.position = i; this.startCurrent(); }
  playNext(t) { this.insert(t, true); }
  enqueue(t) { this.insert(t, false); }
  insert(t, next) {
    if (!this.currentTrack || !this.queue.length) return this.play([t], 0);
    const c = { ...t, id: crypto.randomUUID() };
    this.queue.splice(next ? Math.min(this.position + 1, this.queue.length) : this.queue.length, 0, c);
    if (this.shuffle) { const i = next && this.currentTrack ? this.originalQueue.findIndex((x) => x.id === this.currentTrack.id) : -1; i >= 0 ? this.originalQueue.splice(i + 1, 0, c) : this.originalQueue.push(c); }
    else this.originalQueue = [...this.queue];
    this.emitState();
  }
  moveInQueue(from, to) { const [t] = this.queue.splice(from, 1); this.queue.splice(to, 0, t); if (!this.shuffle) this.originalQueue = [...this.queue]; this.syncPosition(); this.emitState(); }
  removeFromQueue(i) {
    const t = this.queue[i]; if (!t || t.id === this.currentTrack?.id) return;
    this.queue = this.queue.filter((x) => x.id !== t.id); this.originalQueue = this.originalQueue.filter((x) => x.id !== t.id); this.syncPosition(); this.emitState();
  }
  clearUpcoming() { if (!this.currentTrack) return; this.queue = [this.currentTrack]; this.originalQueue = [this.currentTrack]; this.position = 0; this.emitState(); }
  syncPosition() { if (!this.currentTrack) return; const i = this.queue.findIndex((x) => x.id === this.currentTrack.id); if (i >= 0) this.position = i; }
  applyShuffle() {
    if (!this.currentTrack || !this.queue.length) return;
    if (this.shuffle) { const rest = this.queue.filter((x) => x.id !== this.currentTrack.id); shuffleInPlace(rest); this.queue = [this.currentTrack, ...rest]; }
    else this.queue = [...this.originalQueue];
    this.syncPosition();
  }
  advance(auto) {
    if (!this.queue.length) return;
    if (this.position + 1 < this.queue.length) { this.position++; this.startCurrent(); }
    else if (this.repeatMode === 'all' || !auto) { if (this.shuffle) shuffleInPlace(this.queue); this.position = 0; this.startCurrent(); }
    else { this.pauseNow(); this.seek(0); }
  }
  trackEnded() {
    if (this.sleepAfterTrack) { this.sleepAfterTrack = false; this.pauseNow(); this.seek(0); return; }
    if (this.repeatMode === 'one') { this.seek(0); this.resume(); } else this.advance(true);
  }
  playbackFailed(message) {
    this.isLoading = false; this.loaded = false;
    if (this.currentTrack) this.errorMessage = `${this.currentTrack.artist} — ${this.currentTrack.title}: ${message}`;
    this.failureStreak++; this.emitState();
    if (this.failureStreak <= 5) this.advance(true);
  }

  // ---------- загрузка трека ----------
  async startCurrent() {
    const track = this.queue[this.position]; if (!track) return;
    const token = ++this.loadToken;
    this.intent = true; this.spectrum.reset(); this.preEqSpectrum.reset(); this.recordedTrackId = null; this.lastTick = Date.now();
    this.currentTrack = track; this.isLoading = 'resolving'; this.loaded = false; this.currentTime = 0; this.duration = track.duration || 0;
    this.switching = true; this.audio.pause(); this.switching = false; this.isPlaying = false;
    this.emitState(); this.ev.emit('time'); this.updateSession();
    try {
      if (!isPlayable(track)) throw new Error('У трека нет источника звука.');
      this.ensureGraph();
      const r = await unwrap(api().resolve(track));
      if (token !== this.loadToken) return;
      this.isLoading = true;
      this.audio.src = r.url; this.audio.preservesPitch = true; this.audio.mozPreservesPitch = true; this.audio.webkitPreservesPitch = true; this.audio.playbackRate = this.playbackRate;
      await this.audio.play();
      if (token !== this.loadToken) return;
      this.loaded = true; this.isLoading = false; this.isPlaying = true; this.failureStreak = 0; this.errorMessage = null;
      this.emitState(); this.updateSession();
    } catch (e) {
      if (token !== this.loadToken || e?.name === 'AbortError') return;
      this.playbackFailed(e.message || String(e));
    }
  }

  // ---------- тик / история ----------
  tick() {
    if (this.sleepDeadline) {
      const rem = (this.sleepDeadline - Date.now()) / 1000;
      if (rem <= 0) { this.sleepDeadline = null; this.sleepRemaining = null; this.sleepTimerMinutes = null; this.pauseNow(); }
      else this.sleepRemaining = rem;
    }
    if (!this.currentTrack) return;
    this.updateHistory(this.currentTrack);
    if (this.loaded) { this.currentTime = this.audio.currentTime || 0; if (Number.isFinite(this.audio.duration) && this.audio.duration > 0) this.duration = this.audio.duration; }
    this.ev.emit('time');
  }
  updateHistory(track) {
    const now = Date.now();
    if (this.isPlaying) {
      if (this.recordedTrackId !== track.id) {
        this.history.push({ track, playedAt: now, listenedSeconds: 0 }); this.recordedTrackId = track.id; this.history = this.history.slice(-200);
        const day = this.dailyStats[localDayKey(now)] ||= emptyDayStats();
        day.trackCount += 1;
        this.refreshSummary(); this.persistHistory(); this.persistStats(); this.lastHistorySave = now;
      }
      const el = Math.min(Math.max((now - this.lastTick) / 1000, 0), 1); const last = this.history[this.history.length - 1];
      if (el > 0 && last?.track.id === track.id) {
        last.listenedSeconds += el;
        const day = this.dailyStats[localDayKey(now)] ||= emptyDayStats();
        day.listeningSeconds += el;
      }
      if (now - this.lastHistorySave >= 5000) { this.persistHistory(); this.persistStats(); this.refreshSummary(); this.lastHistorySave = now; }
    }
    this.lastTick = now;
  }
  persistHistory() { try { localStorage.setItem(HISTORY_KEY, JSON.stringify(this.history)); } catch {} }
  persistStats() {
    try {
      const cutoff = localDayKey(Date.now() - 30 * 864e5);
      for (const key of Object.keys(this.dailyStats || {})) if (key < cutoff) delete this.dailyStats[key];
      localStorage.setItem(LISTENING_STATS_KEY, JSON.stringify(this.dailyStats || {}));
    } catch {}
  }
  refreshSummary() {
    const cutoff = localDayKey(Date.now() - 7 * 864e5);
    const recentDays = Object.entries(this.dailyStats || {}).filter(([day]) => day >= cutoff).map(([, value]) => value);
    this.weeklyListeningSeconds = recentDays.reduce((sum, day) => sum + (Number(day.listeningSeconds) || 0), 0);
    this.weeklyTrackCount = recentDays.reduce((sum, day) => sum + (Number(day.trackCount) || 0), 0);
    const seen = new Set(); this.recentlyPlayed = [...this.history].reverse().filter((r) => { const k = favoriteKey(r.track); if (seen.has(k)) return false; seen.add(k); return true; }).slice(0, 8).map((r) => r.track);
    this.ev.emit('summary');
  }

  // ---------- системные медиа-клавиши ----------
  setupSession() {
    if (!('mediaSession' in navigator)) return; const ms = navigator.mediaSession;
    const set = (n, f) => { try { ms.setActionHandler(n, f); } catch {} };
    set('play', () => this.resume()); set('pause', () => this.pauseNow());
    set('previoustrack', () => this.previous()); set('nexttrack', () => this.next());
    set('seekto', (d) => { if (d.seekTime != null) this.seek(d.seekTime); });
  }
  updateSession() {
    if (!('mediaSession' in navigator)) return; const t = this.currentTrack;
    if (!t) { navigator.mediaSession.metadata = null; return; }
    const art = coverSrc(t);
    try { navigator.mediaSession.metadata = new MediaMetadata({ title: t.title, artist: t.artist, artwork: art ? [{ src: art, sizes: '512x512' }] : [] }); } catch {}
    navigator.mediaSession.playbackState = this.isPlaying ? 'playing' : 'paused';
  }
}

function shuffleInPlace(a) { for (let i = a.length - 1; i > 0; i--) { const j = Math.floor(Math.random() * (i + 1)); [a[i], a[j]] = [a[j], a[i]]; } return a; }

