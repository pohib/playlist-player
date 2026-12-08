// On-demand renderer performance capture. Sampling is opt-in and stops automatically.
const listeners = new Set();
let active = false;
let latest = null;
let capture = null;
const percentile = (values, p) => {
  if (!values.length) return 0;
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.min(sorted.length - 1, Math.max(0, Math.ceil(sorted.length * p) - 1))];
};
const round = (value, digits = 1) => Number.isFinite(value) ? Number(value.toFixed(digits)) : 0;
export function summarizeAppPerformance({ frameIntervals = [], longTasks = [], timerDrifts = [], operationTimings = {}, scrollIntervals = [], elapsedMs = 0, memory = null, domNodes = 0, resourceCount = 0, animationCount = 0 } = {}) {
  const meanFrame = frameIntervals.length ? frameIntervals.reduce((sum, value) => sum + value, 0) / frameIntervals.length : 0;
  const operations = Object.fromEntries(Object.entries(operationTimings).map(([name, values]) => [name, {
    count: values.length, avgMs: round(values.reduce((sum, value) => sum + value, 0) / Math.max(1, values.length), 2),
    p95Ms: round(percentile(values, .95), 2), maxMs: round(Math.max(0, ...values), 2)
  }]));
  const heap = memory && Number.isFinite(memory.usedJSHeapSize) ? { usedMB:round(memory.usedJSHeapSize / 1048576), limitMB:round(memory.jsHeapSizeLimit / 1048576) } : null;
  return {
    elapsedMs:Math.round(elapsedMs), fps:round(meanFrame ? 1000 / meanFrame : 0),
    frameP95Ms:round(percentile(frameIntervals, .95), 2), frameMaxMs:round(Math.max(0, ...frameIntervals), 2),
    framesOver20Ms:frameIntervals.filter((v) => v > 20).length, framesOver50Ms:frameIntervals.filter((v) => v > 50).length,
    frameSamples:frameIntervals.length, longTaskCount:longTasks.length,
    longTaskTotalMs:round(longTasks.reduce((sum, v) => sum + v, 0), 1), longTaskMaxMs:round(Math.max(0, ...longTasks), 1),
    timerDriftP95Ms:round(percentile(timerDrifts, .95), 1), scrollEvents:scrollIntervals.length,
    scrollIntervalP95Ms:round(percentile(scrollIntervals, .95), 1), operations, memory:heap,
    domNodes, resourceCount, animationCount
  };
}
const emit = () => { const state = { active, latest }; for (const listener of listeners) { try { listener(state); } catch {} } };
export function getAppPerformanceSnapshot() { return { active, latest }; }
export function onAppPerformanceChange(listener) { listeners.add(listener); return () => listeners.delete(listener); }
export function recordAppTiming(name, durationMs) {
  if (!active || !capture || !Number.isFinite(durationMs) || durationMs < 0) return;
  const values = capture.operationTimings[name] || (capture.operationTimings[name] = []);
  values.push(durationMs); if (values.length > 300) values.shift();
}
export function startAppPerformanceCapture(durationMs = 15000) {
  if (active || typeof window === 'undefined' || typeof document === 'undefined') return false;
  const duration = Math.max(5000, Math.min(60000, Number(durationMs) || 15000));
  active = true;
  const startedAt = performance.now();
  capture = { frameIntervals:[], longTasks:[], timerDrifts:[], operationTimings:{}, scrollIntervals:[] };
  let lastFrame = 0, expectedTimer = startedAt + 250, lastScroll = 0, rafId = 0;
  let observer = null;
  const frame = (now) => {
    if (!active) return;
    if (lastFrame) { const interval = now - lastFrame; if (interval > 0 && interval < 1000) capture.frameIntervals.push(interval); }
    lastFrame = now; rafId = requestAnimationFrame(frame);
  };
  const timer = setInterval(() => { const now = performance.now(); capture.timerDrifts.push(Math.max(0, now - expectedTimer)); expectedTimer = now + 250; }, 250);
  const onScroll = () => { const now = performance.now(); if (lastScroll) capture.scrollIntervals.push(now - lastScroll); lastScroll = now; };
  document.addEventListener('scroll', onScroll, true);
  if (typeof PerformanceObserver !== 'undefined') {
    try { observer = new PerformanceObserver((list) => { for (const entry of list.getEntries()) capture.longTasks.push(entry.duration); }); observer.observe({ type:'longtask', buffered:false }); }
    catch { observer = null; }
  }
  rafId = requestAnimationFrame(frame); emit();
  setTimeout(() => {
    if (!active) return;
    active = false; cancelAnimationFrame(rafId); clearInterval(timer);
    document.removeEventListener('scroll', onScroll, true); observer?.disconnect();
    const memory = performance.memory ? { usedJSHeapSize:performance.memory.usedJSHeapSize, jsHeapSizeLimit:performance.memory.jsHeapSizeLimit } : null;
    latest = summarizeAppPerformance({ ...capture, elapsedMs:performance.now()-startedAt, memory,
      domNodes:document.getElementsByTagName('*').length, resourceCount:performance.getEntriesByType('resource').length,
      animationCount:document.getAnimations?.().length || 0 });
    capture = null; emit();
  }, duration);
  return true;
}
