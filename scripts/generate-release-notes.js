'use strict';

const fs = require('node:fs');
const path = require('node:path');

function buildReleaseNotes(version, changelog) {
  const lines = String(changelog).split(/\r?\n/);
  const heading = /^##\s+(\d+\.\d+\.\d+)\s*$/;
  const first = lines.findIndex((line) => heading.test(line));
  if (first < 0) throw new Error('CHANGELOG.md не содержит заголовка версии.');
  const match = lines[first].match(heading);
  if (match[1] !== String(version)) {
    throw new Error(`Версия package.json (${version}) не совпадает с верхней версией CHANGELOG.md (${match[1]}).`);
  }
  let end = lines.length;
  for (let i = first + 1; i < lines.length; i++) {
    if (heading.test(lines[i])) { end = i; break; }
  }
  const section = lines.slice(first + 1, end).join('\n').trim();
  if (!section) throw new Error(`Для версии ${version} отсутствуют заметки релиза.`);
  return `# Playlist Player для Windows\n\n## ${version}\n\n${section}\n`;
}

function generateReleaseNotes(root = path.resolve(__dirname, '..')) {
  const pkg = JSON.parse(fs.readFileSync(path.join(root, 'package.json'), 'utf8'));
  const changelog = fs.readFileSync(path.join(root, 'CHANGELOG.md'), 'utf8');
  const notes = buildReleaseNotes(pkg.version, changelog);
  fs.writeFileSync(path.join(root, '.github', 'release-notes-pc.md'), notes);
  if (process.env.GITHUB_OUTPUT) fs.appendFileSync(process.env.GITHUB_OUTPUT, `version=${pkg.version}\n`);
  return notes;
}

if (require.main === module) {
  try {
    generateReleaseNotes();
    console.log('Release notes generated from the current CHANGELOG.md version.');
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}

module.exports = { buildReleaseNotes, generateReleaseNotes };
