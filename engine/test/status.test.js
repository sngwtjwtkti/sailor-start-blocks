"use strict";
const assert = require('node:assert/strict');
const { statusSentence } = require('../src/status');
assert.equal(statusSentence(4, 'Playtesting on 3 screen sizes', 3), 'Playtesting on 3 screen sizes. Still working on this step (3s).');
assert.equal(statusSentence(2, '', 0), 'Writing and refining your game.');
console.log('Live status uses current phase and elapsed time only.');