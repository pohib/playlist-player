import fs from 'node:fs';
import { spawnSync } from 'node:child_process';
import path from 'node:path';
import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';

// Fast source-contract tests for desktop UI behavior; no browser/Electron required.
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const read = (p) => fs.readFileSync(path.join(root, p), 'utf8');
const components = read('renderer/js/components.js');
const sheets = read('renderer/js/sheets.js');
const views = read('renderer/js/views.js');
const playerUi = read('renderer/js/player-ui.js');
const css = read('renderer/style.css');

assert.ok(components.includes("if (opts.spectrum && cur)"), 'playlist spectrum must be attached only to the current track row');
assert.ok(views.includes("{ spectrum: false }"), 'global search rows must not render playlist spectrum');
assert.ok(sheets.includes("spectrumCanvas('eq-live-spectrum')") && sheets.includes('canvas, liveSpectrum'), 'equalizer must render the live FFT analyzer');
assert.ok(playerUi.includes('function paintVolumeRange') && playerUi.includes('paintVolumeRange(vol, p.volume)'), 'mini and full player volume sliders must render a filled track');
assert.ok(css.includes('.pl-head { justify-content: center;'), 'playlist header must be centered');
assert.ok(css.includes('.dlpanel { width: min(640px, 100%); margin: 0 auto 18px;'), 'download panel must be centered');
assert.ok(css.includes('backdrop-filter: blur(30px) saturate(1.35)'), 'download panel must use glass blur');
assert.ok(css.includes('backdrop-filter: blur(18px) saturate(1.2)'), 'track rows must use glass blur');
assert.ok(css.includes('backdrop-filter: blur(36px) saturate(1.4)'), 'modal sheets must use glass blur');

const informalAddress = /\b(ты|тебе|тебя|твой|твоя|твои|твоё|твоего|твоей|твоим|твою|можешь|нажми|выбери|введи|открой|перезапусти|укажи|подключи|перетащи|добавь|вставь|сохрани|проверь|запусти|перейди|скачай|установи|создай|авторизуйся|выйди|привяжи|попробуй|посмотри|включи|отключи)\b/i;
for (const file of ['README.md', 'build-windows.bat', 'renderer/js/views.js', 'renderer/js/sheets.js']) {
  assert.doesNotMatch(read(file), informalAddress, `informal second-person wording must not appear in ${file}`);
}
assert.ok(css.includes('/* ===== Визуальная полировка PC-интерфейса ===== */'));
assert.ok(read('renderer/index.html').includes('js/boot-guard.js'), 'startup guard must load before the application module');
assert.ok(read('renderer/index.html').includes('boot-loading'), 'HTML must show a visible startup state before app mount');
assert.match(read('renderer/js/app.js'), /mount\(\);\s*buildTop\(\);\s*render\(\);\s*window\.__app = ctx;\s*try\s*\{\s*await initMedia\(\)/, 'the UI must mount before asynchronous media initialization');
assert.ok(read('renderer/js/app.js').includes('window.__playlistBootFailed?.(error)'), 'fatal boot errors must be surfaced to the user');
assert.ok(read('renderer/js/boot-guard.js').includes("addEventListener('unhandledrejection'"), 'unhandled startup rejections must be reported');
assert.ok(read('renderer/style.css').includes('.boot-error[hidden]'), 'startup diagnostics must have a visible styled state');

console.log('All PC UI contract checks passed.');

// Parse every shipped JavaScript module before packaging. The previous renderer startup
// regression escaped the unit tests because ES modules were not imported by Node tests.
const jsFiles = fs.readdirSync(path.join(root, 'renderer/js')).filter((name) => name.endsWith('.js'))
  .map((name) => path.join(root, 'renderer/js', name));
for (const file of [...jsFiles, path.join(root, 'main.js'), path.join(root, 'preload.js')]) {
  const checked = spawnSync(process.execPath, ['--check', file], { encoding: 'utf8' });
  assert.equal(checked.status, 0, `JavaScript syntax error in ${path.relative(root, file)}:\\n${checked.stderr || checked.stdout}`);
}
assert.doesNotMatch(sheets, /keepScreenAwake|Не давать экрану гаснуть|setKeepAwake/, 'screen-awake setting must not be exposed in PC settings');
assert.doesNotMatch(read('renderer/js/prefs.js'), /keepScreenAwake/, 'screen-awake preference must be removed from PC settings');
assert.doesNotMatch(read('renderer/js/app.js'), /keepScreenAwake|setKeepAwake/, 'PC startup must not toggle display sleep');


assert.ok(read('renderer/js/store.js').includes('async setTrackCover('), 'tracks must support persistent custom artwork');
assert.ok(read('renderer/js/store.js').includes('async resetTrackCover('), 'tracks must support restoring original artwork');
assert.ok(read('renderer/js/media.js').includes('t.customCoverPath ? fileUrl(t.customCoverPath)'), 'custom artwork must be used before source artwork');
assert.ok(read('renderer/js/sheets.js').includes('Изменить обложку'), 'track editor must expose artwork editing');
assert.doesNotMatch(read('main.js'), /powerSaveBlocker|power:keepAwake|blockerId/, 'display sleep prevention must be removed from main process');
assert.doesNotMatch(read('preload.js'), /setKeepAwake|power:keepAwake/, 'display sleep prevention must be removed from preload bridge');

assert.ok(read('renderer/js/player-ui.js').includes("stageHost.addEventListener('pointerup'"), 'full player must support swipe navigation on the cover');
assert.ok(read('renderer/style.css').includes('@keyframes pc-cover-out-left'), 'cover swipe transitions must be animated');
