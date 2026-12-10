'use strict';

const assert = require('node:assert/strict');
const { buildReleaseNotes } = require('../scripts/generate-release-notes');

const changelog = `## 1.6.89

- Current improvement.

## 1.6.88

- Old release note.
`;
const notes = buildReleaseNotes('1.6.89', changelog);
assert.match(notes, /## 1\.6\.89/);
assert.match(notes, /Current improvement/);
assert.doesNotMatch(notes, /1\.6\.88|Old release note/);
assert.throws(() => buildReleaseNotes('1.6.90', changelog), /не совпадает/);
assert.throws(() => buildReleaseNotes('1.6.89', 'No version heading'), /не содержит заголовка/);
console.log('All release-note generation checks passed.');
