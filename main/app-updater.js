'use strict';

const fs = require('fs');
const path = require('path');
const crypto = require('crypto');
const { Transform } = require('stream');
const { Readable } = require('stream');
const { pipeline } = require('stream/promises');
const { spawn } = require('child_process');
const { net } = require('electron');

const RELEASE_API = 'https://api.github.com/repos/pohib/playlist-player/releases/tags/pc-port-latest';
const ALLOWED_DOWNLOAD_HOSTS = new Set(['github.com', 'release-assets.githubusercontent.com', 'objects.githubusercontent.com']);

function compareVersions(left, right) {
  const a = String(left).split('.').map((part) => Number.parseInt(part, 10) || 0);
  const b = String(right).split('.').map((part) => Number.parseInt(part, 10) || 0);
  for (let i = 0; i < Math.max(a.length, b.length); i++) {
    const av = a[i] || 0, bv = b[i] || 0;
    if (av !== bv) return av > bv ? 1 : -1;
  }
  return 0;
}

function selectReleaseAsset(assets, portable) {
  const pattern = portable
    ? /^Playlist\.Player\.(\d+\.\d+\.\d+)\.exe$/i
    : /^Playlist\.Player\.Setup\.(\d+\.\d+\.\d+)\.exe$/i;
  const asset = (assets || []).find((item) => pattern.test(item.name || ''));
  if (!asset) throw new Error(portable
    ? 'В последнем релизе не найден portable EXE.'
    : 'В последнем релизе не найден установщик Windows.');
  const match = asset.name.match(pattern);
  const digest = String(asset.digest || '').replace(/^sha256:/i, '').toLowerCase();
  if (!/^https:\/\/github\.com\/pohib\/playlist-player\/releases\/download\/pc-port-latest\//.test(asset.browser_download_url || '')) {
    throw new Error('GitHub вернул недопустимую ссылку на обновление.');
  }
  if (!/^[a-f0-9]{64}$/.test(digest)) throw new Error('В релизе отсутствует SHA-256 файла обновления.');
  if (!Number.isFinite(asset.size) || asset.size <= 0) throw new Error('GitHub не сообщил корректный размер обновления.');
  return { name: asset.name, version: match[1], url: asset.browser_download_url, sha256: digest, size: asset.size };
}

async function checkForUpdate(currentVersion, options = {}) {
  const response = await (options.fetch || net.fetch)(RELEASE_API, {
    headers: { Accept: 'application/vnd.github+json', 'User-Agent': 'Playlist-Player-Windows' }
  });
  if (!response.ok) throw new Error(response.status === 404 ? 'Релиз Windows пока не опубликован.' : `GitHub вернул HTTP ${response.status}.`);
  const release = await response.json();
  const portable = options.portable ?? Boolean(process.env.PORTABLE_EXECUTABLE_FILE);
  const asset = selectReleaseAsset(release.assets, portable);
  return {
    currentVersion,
    latestVersion: asset.version,
    hasUpdate: compareVersions(asset.version, currentVersion) > 0,
    releaseName: release.name || 'Playlist Player PC',
    releaseNotes: (() => { const body = String(release.body || ''); const sections = body.split(/\n(?=##\s+\d)/); return (sections.find((section) => section.includes(asset.version)) || sections[0] || '').replace(/^#[^\n]*\n?/gm, '').trim().slice(0, 900); })(),
    releaseUrl: release.html_url || 'https://github.com/pohib/playlist-player/releases/tag/pc-port-latest',
    portable,
    ...asset
  };
}

async function downloadUpdate(update, tempDirectory, onProgress = () => {}) {
  if (!update || !update.hasUpdate) throw new Error('Нет доступного обновления для загрузки.');
  const url = new URL(update.url);
  if (url.protocol !== 'https:' || !ALLOWED_DOWNLOAD_HOSTS.has(url.hostname)) throw new Error('Недопустимый адрес загрузки обновления.');
  const response = await net.fetch(url.href, { headers: { 'User-Agent': 'Playlist-Player-Windows' } });
  if (!response.ok || !response.body) throw new Error(`Не удалось скачать обновление: HTTP ${response.status}.`);
  const finalUrl = new URL(response.url || url.href);
  if (finalUrl.protocol !== 'https:' || !ALLOWED_DOWNLOAD_HOSTS.has(finalUrl.hostname)) throw new Error('Сервер перенаправил загрузку на недоверенный адрес.');

  fs.mkdirSync(tempDirectory, { recursive: true });
  const destination = path.join(tempDirectory, `PlaylistPlayer-${update.latestVersion}-update.exe`);
  const temporary = destination + '.part';
  const hash = crypto.createHash('sha256');
  let downloaded = 0;
  try {
    await pipeline(
      Readable.fromWeb(response.body),
      new Transform({
        transform(chunk, _encoding, callback) {
          downloaded += chunk.length;
          if (downloaded > update.size) return callback(new Error('Размер загрузки превысил размер файла в релизе.'));
          hash.update(chunk);
          onProgress({ downloaded, total: update.size });
          callback(null, chunk);
        }
      }),
      fs.createWriteStream(temporary)
    );
    if (downloaded !== update.size) throw new Error(`Файл загружен не полностью: ${downloaded} из ${update.size} байт.`);
    if (hash.digest('hex') !== update.sha256) throw new Error('SHA-256 обновления не совпадает. Запуск заблокирован.');
    fs.renameSync(temporary, destination);
    return destination;
  } catch (error) {
    try { fs.rmSync(temporary, { force: true }); } catch {}
    try { fs.rmSync(destination, { force: true }); } catch {}
    throw error;
  }
}

// Удаляем только артефакты, созданные нашим updater: не затрагиваем другие EXE
// во временной папке и никогда не удаляем файл, который сейчас запускается.
function cleanupUpdateFiles(tempDirectory, preserveFile = null) {
  let entries;
  try { entries = fs.readdirSync(tempDirectory, { withFileTypes: true }); }
  catch { return []; }
  const preserved = preserveFile ? path.resolve(preserveFile).toLowerCase() : null;
  const removed = [];
  for (const entry of entries) {
    if (!entry.isFile() || !/^PlaylistPlayer-\\d+\\.\\d+\\.\\d+-update\\.exe(?:\\.part)?$/i.test(entry.name)) continue;
    const candidate = path.resolve(tempDirectory, entry.name);
    if (preserved && candidate.toLowerCase() === preserved) continue;
    try {
      fs.rmSync(candidate, { force: true });
      removed.push(candidate);
    } catch {
      // Заблокированные Windows файлы будут повторно проверены при следующем запуске.
    }
  }
  return removed;
}

function launchUpdate(file, portable, quit = () => {}) {
  if (!file || !fs.existsSync(file)) throw new Error('Файл обновления не найден. Повторите загрузку.');
  const env = { ...process.env };
  if (portable) delete env.PORTABLE_EXECUTABLE_FILE;
  return new Promise((resolve, reject) => {
    const child = spawn(file, [], { detached: true, stdio: 'ignore', windowsHide: false, env });
    child.once('error', reject);
    child.once('spawn', () => { cleanupUpdateFiles(path.dirname(file), file); child.unref(); quit(); resolve(true); });
  });
}

module.exports = { compareVersions, selectReleaseAsset, checkForUpdate, downloadUpdate, launchUpdate, cleanupUpdateFiles };
