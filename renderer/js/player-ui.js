// Мини-плеер и полноэкранный плеер
import { h, formatTime, clamp } from './util.js';
import { icon } from './icons.js';
import { popMenu, toast } from './ui-core.js';
import { animatedCover, spectrumCanvas, trackCover, fillCover } from './components.js';
import { recordAppTiming } from './performance.js';
import { prefs } from './prefs.js';
import { coverSrc } from './media.js';
import { queueSheet, sleepSheet, eqSheet } from './sheets.js';
import { favoriteKey } from './store.js';

/** Полоса перемотки с перетаскиванием. */
export function seekBar(player) {
  const fl = h('div.fl'), kn = h('div.kn'); const el = h('div.seek', h('div.tr'), fl, kn); let drag = false, dragVal = 0;
  const frac = () => { const d = player.duration || player.currentTrack?.duration || 0; return d > 0 ? clamp((drag ? dragVal : player.currentTime) / d, 0, 1) : 0; };
  el.update = () => { const f = frac() * 100; fl.style.width = f + '%'; kn.style.left = f + '%'; };
  const at = (e) => { const r = el.getBoundingClientRect(); return clamp((e.clientX - r.left) / r.width, 0, 1) * (player.duration || player.currentTrack?.duration || 0); };
  el.addEventListener('pointerdown', (e) => { el.setPointerCapture(e.pointerId); drag = true; el.classList.add('drag'); dragVal = at(e); el.update(); el.dispatchEvent(new CustomEvent('scrub', { detail: dragVal }));
    const mv = (ev) => { dragVal = at(ev); el.update(); el.dispatchEvent(new CustomEvent('scrub', { detail: dragVal })); };
    const up = (ev) => { el.removeEventListener('pointermove', mv); el.removeEventListener('pointerup', up); drag = false; el.classList.remove('drag'); player.seek(at(ev)); el.update(); };
    el.addEventListener('pointermove', mv); el.addEventListener('pointerup', up); });
  el.isDragging = () => drag; el.dragValue = () => dragVal; el.update(); return el;
}

const rateLabel = (r) => (r === 1 ? '1×' : r + '×');

function paintVolumeRange(input, value) {
  const pct = Math.round(clamp(value, 0, 1) * 1000) / 10;
  input.style.background = `linear-gradient(90deg, var(--a), var(--b) ${pct}%, rgba(255,255,255,.14) ${pct}%, rgba(255,255,255,.14) 100%)`;
}

// ======================= мини-плеер =======================
export function createMini(ctx) {
  const p = ctx.player, root = h('div'); let lastTrackId = null, lastPrefs = '', prog, miniSeek, miniElapsed, miniDuration, volSlider, seeking = false, lastSeekCommit = null;
  let lastMiniElapsed = null, lastMiniDuration = null, lastMiniProgress = -1, lastMiniSeekValue = -1, seekRaf = 0;
  let playBtn, favBtn, shuffleBtn, repeatBtn, volumeBtn, info, coverNode, miniRoot;
  const commitMiniSeek = (input) => {
    const d = p.duration || p.currentTrack?.duration || 0, value = Number(input?.value);
    if (d > 0 && Number.isFinite(value) && value !== lastSeekCommit) {
      lastSeekCommit = value;
      p.seek(d * clamp(value / 1000, 0, 1));
    }
    seeking = false; time();
  };
  const prefsKey = () => `${prefs.get('app.spectrum.mini.enabled')}|${prefs.get('app.coverAnimation.enabled')}`;
  const build = () => {
    const wasMounted = lastTrackId !== null;
    lastMiniElapsed = lastMiniDuration = null; lastMiniProgress = lastMiniSeekValue = -1;
    const t = p.currentTrack;
    if (!t) { root.replaceChildren(); document.body.classList.remove('has-mini'); lastTrackId = null; return; }
    document.body.classList.add('has-mini');
    const playing = p.isPlaying, anim = prefs.get('app.coverAnimation.enabled'), spec = prefs.get('app.spectrum.mini.enabled');
    const cover = h('div.mini-cover', { style: { width: '58px', height: '58px', flex: 'none' } }, animatedCover(t, playing && anim, '13px'));
    coverNode = cover.querySelector('.acover');
    info = h('div.info', h('div.tt', t.title || 'Без названия'), h('div.ta', t.artist || 'Неизвестный исполнитель'),
      p.errorMessage ? h('div.err', { style: { textAlign: 'left' } }, p.errorMessage) : null);
    favBtn = h('button.ibtn', { title: ctx.lib.isFavorite(t) ? 'Убрать из избранного' : 'В избранное', class: ctx.lib.isFavorite(t) ? 'accent' : '', onclick: () => ctx.lib.toggleFavorite(t) }, icon(ctx.lib.isFavorite(t) ? 'heart-fill' : 'heart', 19));
    const transport = h('div.transport-center',
      h('button.ibtn', { title: 'Предыдущий', onclick: () => p.previous() }, icon('back', 22)),
      (playBtn = h('button.pbtn', { title: playing ? 'Пауза' : 'Играть', onclick: () => p.togglePlay() }, p.isLoading ? h('div.spin') : icon(playing ? 'pause' : 'play', 20))),
      h('button.ibtn', { title: 'Следующий', onclick: () => p.next() }, icon('fwd', 22)));
    shuffleBtn = h('button.ibtn' + (p.shuffle ? '.on' : '.off'), { title: p.shuffle ? 'Перемешивание включено — следующие треки идут в случайном порядке' : 'Включить случайный порядок следующих треков', 'aria-label': p.shuffle ? 'Отключить перемешивание' : 'Включить перемешивание', 'aria-pressed': String(p.shuffle), onclick: () => p.setShuffle(!p.shuffle) }, icon('shuffle', 18));
    repeatBtn = h('button.ibtn' + (p.repeatMode !== 'off' ? '.on' : '.off'), { title: p.repeatMode === 'one' ? 'Повтор трека' : p.repeatMode === 'all' ? 'Повтор плейлиста' : 'Повтор выключен', 'aria-pressed': String(p.repeatMode !== 'off'), onclick: () => p.cycleRepeat() }, icon(p.repeatMode === 'one' ? 'repeat1' : 'repeat', 18));
    volumeBtn = h('button.ibtn', { title: 'Выключить звук', style: { width: '30px' }, onclick: () => p.setVolume(p.volume > 0 ? 0 : 1) }, icon(p.volume > 0 ? 'vol' : 'mute', 18));
    volSlider = h('input', { type: 'range', min: 0, max: 1000, step: 1, value: Math.round(p.volume * 1000), 'aria-label': 'Громкость', oninput: (e) => { p.setVolume(e.target.value / 1000); paintVolumeRange(volSlider, p.volume); } });
    const miniSpectrum = spec ? h('div.mini-spectrum', spectrumCanvas('', 'mini')) : null;
    const tools = h('div.mini-tools', favBtn, shuffleBtn, repeatBtn, h('button.ibtn', { title: 'Очередь', onclick: () => queueSheet(ctx) }, icon('list', 19)), h('div.vol', volumeBtn, volSlider));
    miniRoot = h('div.mini' + (playing ? '.playing' : ''), { onclick: (e) => { const path = e.composedPath?.() || []; const controlClick = path.some((node) => node instanceof Element && node.matches('button,input')); if (!controlClick && !e.target.closest('button,input')) ctx.openFull(); } },
      h('div.line', cover, info, transport, ...(miniSpectrum ? [miniSpectrum] : []), tools),
      (miniSeek = h('div.mini-seek-row',
        (miniElapsed = h('span.mini-seek-time', '0:00')),
        h('input.mini-seek', { type: 'range', min: 0, max: 1000, step: 1, value: 0, 'aria-label': 'Позиция воспроизведения', title: 'Перемотка трека',
          onpointerdown: (e) => { if (e.button !== 0) { e.preventDefault(); return; } seeking = true; lastSeekCommit = null; },
          oncontextmenu: (e) => { e.preventDefault(); },
          onblur: () => { seeking = false; time(); },
          oninput: (e) => { seeking = true; lastSeekCommit = null; const d = p.duration || p.currentTrack?.duration || 0; const v = d * (Number(e.target.value) / 1000); if (miniElapsed) miniElapsed.textContent = formatTime(v); e.target.style.setProperty('--seek-progress', (Number(e.target.value) / 10) + '%'); },
          onchange: (e) => commitMiniSeek(e.target),
          onpointerup: (e) => { if (e.button === 0 && seeking) commitMiniSeek(e.currentTarget); },
          onpointercancel: () => { seeking = false; time(); }
        }),
        (miniDuration = h('span.mini-seek-time', '—:—')))),
      !spec ? h('div.mprog', (prog = h('i'))) : null);
    if (wasMounted) miniRoot.style.animation = 'none';
    root.replaceChildren(miniRoot); lastTrackId = t.id; lastPrefs = prefsKey(); paintVolumeRange(volSlider, p.volume); time();
  };
  const patch = () => {
    const t = p.currentTrack;
    if (!t) { if (lastTrackId !== null) build(); return; }
    if (t.id !== lastTrackId || prefsKey() !== lastPrefs) { build(); return; }
    const playing = p.isPlaying;
    miniRoot?.classList.toggle('playing', playing);
    coverNode?.classList.toggle('playing', playing && prefs.get('app.coverAnimation.enabled'));
    if (playBtn) { playBtn.title = playing ? 'Пауза' : 'Играть'; playBtn.replaceChildren(p.isLoading ? h('div.spin') : icon(playing ? 'pause' : 'play', 20)); }
    if (favBtn) { const favorite = ctx.lib.isFavorite(t); favBtn.classList.toggle('accent', favorite); favBtn.title = favorite ? 'Убрать из избранного' : 'В избранное'; favBtn.replaceChildren(icon(favorite ? 'heart-fill' : 'heart', 19)); }
    if (shuffleBtn) { shuffleBtn.classList.toggle('on', p.shuffle); shuffleBtn.classList.toggle('off', !p.shuffle); shuffleBtn.setAttribute('aria-pressed', String(p.shuffle)); shuffleBtn.title = p.shuffle ? 'Перемешивание включено — следующие треки идут в случайном порядке' : 'Включить случайный порядок следующих треков'; shuffleBtn.setAttribute('aria-label', p.shuffle ? 'Отключить перемешивание' : 'Включить перемешивание'); }
    if (repeatBtn) { const active = p.repeatMode !== 'off'; repeatBtn.classList.toggle('on', active); repeatBtn.classList.toggle('off', !active); repeatBtn.setAttribute('aria-pressed', String(active)); repeatBtn.title = p.repeatMode === 'one' ? 'Повтор трека' : p.repeatMode === 'all' ? 'Повтор плейлиста' : 'Повтор выключен'; repeatBtn.replaceChildren(icon(p.repeatMode === 'one' ? 'repeat1' : 'repeat', 18)); }
    if (volumeBtn) { volumeBtn.title = p.volume > 0 ? 'Выключить звук' : 'Включить звук'; volumeBtn.replaceChildren(icon(p.volume > 0 ? 'vol' : 'mute', 18)); }
    const err = info?.querySelector('.err');
    if (p.errorMessage && !err) info.append(h('div.err', { style: { textAlign: 'left' } }, p.errorMessage));
    else if (!p.errorMessage && err) err.remove();
    else if (err) err.textContent = p.errorMessage;
    if (volSlider) { volSlider.value = Math.round(p.volume * 1000); paintVolumeRange(volSlider, p.volume); }
  };
  const time = (position = p.currentTime) => {
    const d = p.duration || p.currentTrack?.duration || 0, cur = clamp(Number(position) || 0, 0, d || Infinity);
    const progress = d > 0 ? clamp(cur / d, 0, 1) : 0;
    if (prog) {
      const scaled = Math.round(progress * 1000) / 1000;
      if (scaled !== lastMiniProgress) { prog.style.transform = `scaleX(${scaled})`; lastMiniProgress = scaled; }
    }
    const durationLabel = d > 0 ? formatTime(d) : '—:—';
    if (miniDuration && durationLabel !== lastMiniDuration) { miniDuration.textContent = durationLabel; lastMiniDuration = durationLabel; }
    if (miniSeek) {
      const input = miniSeek.querySelector('input');
      if (input && !seeking && document.activeElement !== input) {
        const value = d > 0 ? Math.round(progress * 1000) : 0;
        if (value !== lastMiniSeekValue) {
          input.value = value; input.style.setProperty('--seek-progress', (value / 10) + '%');
          lastMiniSeekValue = value;
        }
      }
      if (miniElapsed && !seeking) {
        const elapsedLabel = formatTime(cur);
        if (elapsedLabel !== lastMiniElapsed) { miniElapsed.textContent = elapsedLabel; lastMiniElapsed = elapsedLabel; }
      }
    }
  };
  const ensureSeekAnimation = () => {
    if (p.isPlaying && !seekRaf && !document.hidden) seekRaf = requestAnimationFrame(animateSeek);
  };
  const onPlayerState = () => { patch(); ensureSeekAnimation(); };
  document.addEventListener('visibilitychange', ensureSeekAnimation);
  p.on('state', onPlayerState); p.on('time', time); ctx.lib.on('change', patch);
  // Keep the seek preview synchronized at display cadence only while audio plays.
  // Text and slider DOM writes are deduplicated inside time().
  function animateSeek() {
    seekRaf = 0;
    if (!p.isPlaying || document.hidden) return;
    if (!seeking) {
      const audioTime = Number(p.audio?.currentTime);
      time(Number.isFinite(audioTime) ? audioTime : p.currentTime);
    }
    ensureSeekAnimation();
  }
  build(); ensureSeekAnimation(); return { el: root, update: patch, rebuild: build };
}

// ======================= полный плеер =======================
export function openFullPlayer(ctx) {
  const openStartedAt = performance.now();
  const p = ctx.player; let closed = false; let lastTrackId = null, lastPlaying = null;
  const root = h('div.full');
  const fbg = h('div.fbg'); const stageHost = h('div.stage'); const specHost = h('div');
  const title = h('h2'), artist = h('div.ar'), favBtn = h('button.ibtn'); const seek = seekBar(p); const tcur = h('span'), tdur = h('span');
  const shuf = h('button.ibtn', { title: 'Перемешать', onclick: () => p.setShuffle(!p.shuffle) }, icon('shuffle', 21)); const rep = h('button.ibtn', { title: 'Повтор', onclick: () => p.cycleRepeat() });
  const play = h('button.pbtn.big', { onclick: () => p.togglePlay() }); const note = h('div.note');
  const sleepBtn = h('button.chip', { onclick: () => sleepSheet(ctx) }); const rateBtn = h('button.chip', { onclick: (e) => popMenu(e.currentTarget, [0.5, 0.75, 1, 1.25, 1.5, 2].map((r) => ({ label: rateLabel(r), checked: p.playbackRate === r, onClick: () => p.setRate(r) }))) });
  const vol = h('input', { type: 'range', min: 0, max: 1000, step: 1, 'aria-label': 'Громкость', oninput: (e) => { p.setVolume(e.target.value / 1000); paintVolumeRange(vol, p.volume); } }); const volIc = h('button.ibtn', { style: { width: '30px', height: '30px' }, onclick: () => p.setVolume(p.volume > 0 ? 0 : 1) });
  const close = () => { if (closed) return; closed = true; document.body.classList.remove('full-player-open');
    root.classList.add('closing'); setTimeout(() => { root.remove(); unsubs.forEach((u) => u()); ctx.full = null; }, 230); };
  const ftop = h('div.ftop', h('button.ibtn.round', { title: 'Свернуть', onclick: close }, icon('chev-d', 22)), h('div.lbl', 'СЕЙЧАС ИГРАЕТ'), h('button.ibtn.round', { title: 'Очередь', onclick: () => queueSheet(ctx) }, icon('list', 19)));
  const nav = (cls, ico, fn) => h('button.nav.' + cls, { onclick: fn }, icon(ico, 30));
  const body = h('div.fbody', stageHost, specHost, h('div.titles', h('div.tx', title, artist), favBtn),
    h('div.ctlcard', seek, h('div.times', tcur, tdur), h('div.transport', shuf, h('button.ibtn', { title: 'Предыдущий', onclick: () => p.previous() }, icon('back', 26)), play, h('button.ibtn', { title: 'Следующий', onclick: () => p.next() }, icon('fwd', 26)), rep)),
    h('div.volrow', volIc, vol), h('div.tools', h('button.chip', { onclick: () => queueSheet(ctx) }, icon('list', 14), 'Очередь'), sleepBtn, rateBtn, h('button.chip', { onclick: () => eqSheet(ctx) }, icon('eq', 14), 'Эквалайзер')), note);
  root.append(fbg, ftop, body);
  document.body.append(root); document.body.classList.add('full-player-open'); ctx.full = { close };

  // Desktop equivalent of the iOS cover swipe: horizontal drag on the artwork
  // changes the track, while vertical gestures and controls keep their behavior.
  let coverPointer = null;
  stageHost.addEventListener('pointerdown', (event) => {
    if (!event.target.closest('.acover')) return;
    if (event.button !== undefined && event.button !== 0) return;
    coverPointer = { x: event.clientX, y: event.clientY, id: event.pointerId };
    stageHost.setPointerCapture?.(event.pointerId);
  });
  stageHost.addEventListener('pointerup', (event) => {
    if (!coverPointer || coverPointer.id !== event.pointerId) return;
    const dx = event.clientX - coverPointer.x, dy = event.clientY - coverPointer.y;
    coverPointer = null;
    if (Math.abs(dx) < 72 || Math.abs(dx) < Math.abs(dy) * 1.25) return;
    const direction = dx < 0 ? 'next' : 'previous';
    root.classList.remove('swipe-next', 'swipe-previous', 'swipe-enter-next', 'swipe-enter-previous');
    root.classList.add('swipe-' + direction);
    setTimeout(() => {
      if (closed) return;
      direction === 'next' ? p.next() : p.previous();
      root.classList.remove('swipe-' + direction);
      root.classList.add('swipe-enter-' + direction);
      setTimeout(() => root.classList.remove('swipe-enter-' + direction), 260);
    }, 150);
  });
  stageHost.addEventListener('pointercancel', () => { coverPointer = null; });

  const update = () => {
    const t = p.currentTrack; if (!t) return close();
    const playing = p.isPlaying; root.classList.toggle('playing', playing);
    const anim = prefs.get('app.coverAnimation.enabled'); document.body.classList.toggle('noanim', !anim);
    if (t.id !== lastTrackId || playing !== lastPlaying) {
      if (t.id !== lastTrackId) {
        const src = coverSrc(t); fbg.replaceChildren(h('div.blur', { style: { backgroundImage: src ? `url("${src}")` : 'none' } }), h('div.glow'));
        if (prefs.get('app.spectrum.full.enabled')) fbg.append(spectrumCanvas('', 'full'));
        specHost.replaceChildren(); title.textContent = t.title; artist.textContent = t.artist; stageHost.replaceChildren(h('div.frame'), nav('l', 'chev-l', () => p.previousTrack()), animatedCover(t, playing && anim, '13%'), nav('r', 'chev-r', () => p.next()));
        lastTrackId = t.id;
      } else { const c = stageHost.querySelector('.acover'); c?.classList.toggle('playing', playing && anim); }
      lastPlaying = playing;
    }
    const f = ctx.lib.isFavorite(t); favBtn.className = 'ibtn' + (f ? ' accent' : ''); favBtn.replaceChildren(icon(f ? 'heart-fill' : 'heart', 22)); favBtn.onclick = () => ctx.lib.toggleFavorite(t); favBtn.title = f ? 'Убрать из избранного' : 'В избранное';
    play.replaceChildren(p.isLoading ? h('div.spin', { style: { width: '24px', height: '24px' } }) : icon(playing ? 'pause' : 'play', 30));
    shuf.className = 'ibtn ' + (p.shuffle ? 'on' : 'off'); rep.className = 'ibtn ' + (p.repeatMode !== 'off' ? 'on' : 'off'); rep.replaceChildren(icon(p.repeatMode === 'one' ? 'repeat1' : 'repeat', 21));
    rateBtn.replaceChildren(icon('gauge', 14), rateLabel(p.playbackRate)); rateBtn.classList.toggle('on', p.playbackRate !== 1);
    const sl = p.sleepRemaining != null ? formatTime(p.sleepRemaining) : p.sleepAfterTrack ? 'после трека' : null; sleepBtn.replaceChildren(icon('moon', 14), sl ? `Сон · ${sl}` : 'Таймер сна'); sleepBtn.classList.toggle('on', !!sl);
    vol.value = Math.round(p.volume * 1000); paintVolumeRange(vol, p.volume); volIc.replaceChildren(icon(p.volume > 0 ? 'vol' : 'mute', 18));
    note.textContent = p.errorMessage || ''; note.style.color = p.errorMessage ? '#ff6b6b' : '';
    tick();
  };
  const tick = () => {
    const t = p.currentTrack; if (!t) return; const d = p.duration || t.duration || 0; const cur = seek.isDragging() ? seek.dragValue() : p.currentTime;
    tcur.textContent = formatTime(cur); tdur.textContent = d > 0 ? '-' + formatTime(Math.max(0, d - cur)) : '—:—'; if (!seek.isDragging()) seek.update();
    if (p.sleepRemaining != null) { const sl = `Сон · ${formatTime(p.sleepRemaining)}`; const last = sleepBtn.lastChild; if (last && last.textContent !== sl) last.textContent = sl; }
  };
  seek.addEventListener('scrub', () => tick());
  const unsubs = [p.on('state', update), p.on('time', tick), ctx.lib.on('change', update)];
  // Paint the player shell first; artwork, blur and spectrum are initialized next frame.
  requestAnimationFrame(() => { if (closed) return; update(); recordAppTiming('fullPlayerFirstPaint', performance.now() - openStartedAt); });
}
