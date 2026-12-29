'use strict';
const { test } = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { binaryFor, launch } = require('../bin/dormant.cjs');

test('selects each supported native binary and refuses unsupported platforms', () => {
  assert.equal(binaryFor('win32', 'x64', 'package'), path.join('package', 'native', 'win32-x64', 'dormant.exe'));
  assert.equal(binaryFor('linux', 'x64', 'package'), path.join('package', 'native', 'linux-x64', 'dormant'));
  for (const [platform, arch] of [['darwin', 'arm64'], ['linux', 'arm64'], ['win32', 'ia32']]) {
    assert.throws(() => binaryFor(platform, arch), /supports Windows x64 and Linux x64/);
  }
});

test('preserves arguments and native terminal without invoking a shell', () => {
  const args = ['add', 'C:\\a folder\\a&b', '--theme', 'sakura'];
  const child = {};
  const result = launch(args, {
    platform: 'win32', arch: 'x64', root: 'package with spaces', exists: () => true,
    spawn: (file, received, options) => {
      assert.equal(file, binaryFor('win32', 'x64', 'package with spaces'));
      assert.deepEqual(received, args);
      assert.deepEqual(options, { stdio: 'inherit', shell: false });
      return child;
    }
  });
  assert.equal(result, child);
});

test('reports incomplete packaging before attempting execution', () => {
  assert.throws(() => launch([], { exists: () => false }), /executable is missing/);
});
