'use strict';
const assert = require('node:assert/strict');
const { compareVersions, selectReleaseAsset, checkForUpdate } = require('../main/app-updater');

assert.equal(compareVersions('1.6.32', '1.6.31'), 1);
assert.equal(compareVersions('1.6.31', '1.6.31'), 0);
assert.equal(compareVersions('1.6.9', '1.6.31'), -1);

const digest = 'a'.repeat(64);
const assets = [
  { name: 'Playlist.Player.1.6.32.exe', browser_download_url: 'https://github.com/pohib/playlist-player/releases/download/pc-port-latest/Playlist.Player.1.6.32.exe', digest: `sha256:${digest}`, size: 1024 },
  { name: 'Playlist.Player.Setup.1.6.32.exe', browser_download_url: 'https://github.com/pohib/playlist-player/releases/download/pc-port-latest/Playlist.Player.Setup.1.6.32.exe', digest: `sha256:${digest}`, size: 2048 }
];
assert.equal(selectReleaseAsset(assets, true).version, '1.6.32');
assert.equal(selectReleaseAsset(assets, false).name, 'Playlist.Player.Setup.1.6.32.exe');
assert.throws(() => selectReleaseAsset([], false), /не найден установщик/);
assert.throws(() => selectReleaseAsset([{ ...assets[0], digest: '' }], true), /SHA-256/);
assert.throws(() => selectReleaseAsset([{ ...assets[0], browser_download_url: 'https://evil.example/update.exe' }], true), /недопустимую ссылку/);
(async () => {
  const checked = await checkForUpdate('1.6.31', {
    portable: false,
    fetch: async () => ({
      ok: true,
      json: async () => ({
        name: 'Playlist Player PC — latest',
        html_url: 'https://github.com/pohib/playlist-player/releases/tag/pc-port-latest',
        body: '# Playlist Player for Windows\\n\\n## 1.6.32\\n\\nNew feature\\n\\n## 1.6.31\\nOld notes',
        assets
      })
    })
  });
  assert.equal(checked.hasUpdate, true);
  assert.equal(checked.latestVersion, '1.6.32');
  assert.match(checked.releaseNotes, /New feature/);
  assert.doesNotMatch(checked.releaseNotes, /Old notes/);
  console.log('All PC updater checks passed.');
})().catch((error) => { console.error(error); process.exitCode = 1; });
