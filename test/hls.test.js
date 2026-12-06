'use strict';
// Генерирует AES-128 HLS (AAC в MPEG-TS) через ffmpeg, поднимает локальный сервер,
// прогоняет main/hls.js и проверяет, что на выходе валидный AAC нужной длительности.
const { execFileSync, spawnSync } = require('child_process');
const fs = require('fs'), os = require('os'), path = require('path'), http = require('http'), crypto = require('crypto');
const { hlsToFile } = require('../main/hls');

if (spawnSync('ffmpeg', ['-version']).status !== 0) { console.log('SKIP: ffmpeg не найден'); process.exit(0); }
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'hls-'));
fs.writeFileSync(path.join(dir, 'k.key'), crypto.randomBytes(16));
fs.writeFileSync(path.join(dir, 'ki.txt'), `k.key\n${path.join(dir, 'k.key')}\n`);
execFileSync('ffmpeg', ['-v', 'error', '-f', 'lavfi', '-i', 'sine=frequency=440:duration=12', '-c:a', 'aac', '-b:a', '96k',
  '-hls_time', '4', '-hls_key_info_file', path.join(dir, 'ki.txt'), '-hls_playlist_type', 'vod',
  '-hls_segment_filename', path.join(dir, 's%d.ts'), path.join(dir, 'index.m3u8')]);

const srv = http.createServer((q, r) => {
  const f = path.join(dir, path.basename(q.url.split('?')[0]));
  if (!fs.existsSync(f)) { r.statusCode = 404; return r.end(); }
  r.end(fs.readFileSync(f));
}).listen(0, '127.0.0.1', async () => {
  try {
    const out = await hlsToFile(`http://127.0.0.1:${srv.address().port}/index.m3u8`, {}, path.join(dir, 'out'));
    const dur = parseFloat(execFileSync('ffprobe', ['-v', 'error', '-show_entries', 'format=duration', '-of', 'csv=p=0', out]).toString());
    const codec = execFileSync('ffprobe', ['-v', 'error', '-show_entries', 'stream=codec_name', '-of', 'csv=p=0', out]).toString().trim();
    if (!out.endsWith('.aac') || codec !== 'aac' || Math.abs(dur - 12) > 0.6) throw new Error(`bad result ${out} ${codec} ${dur}`);
    console.log(`OK: HLS AES-128 -> ${path.basename(out)}, codec=${codec}, ${dur.toFixed(2)}s`);
  } catch (e) { console.error('FAIL', e); process.exitCode = 1; }
  srv.close();
});
