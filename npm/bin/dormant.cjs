#!/usr/bin/env node
'use strict';

const path = require('node:path');
const fs = require('node:fs');
const { spawn } = require('node:child_process');

function binaryFor(platform, arch, root = path.join(__dirname, '..')) {
  if (arch !== 'x64' || !['win32', 'linux'].includes(platform)) {
    throw new Error(`DORMANT's npm build supports Windows x64 and Linux x64; this is ${platform}/${arch}. See https://github.com/udbhavnc7/dormant/releases for other downloads.`);
  }
  return path.join(root, 'native', `${platform}-${arch}`, platform === 'win32' ? 'dormant.exe' : 'dormant');
}

function launch(args, options = {}) {
  const platform = options.platform || process.platform;
  const arch = options.arch || process.arch;
  const executable = binaryFor(platform, arch, options.root);
  if (!(options.exists || fs.existsSync)(executable)) {
    throw new Error('DORMANT executable is missing from this package. Reinstall the npm package, or download the portable release from https://github.com/udbhavnc7/dormant/releases.');
  }
  return (options.spawn || spawn)(executable, args, { stdio: 'inherit', shell: false });
}

function main() {
  try {
    const child = launch(process.argv.slice(2));
    // Ctrl+C reaches the native child through its shared terminal. Let it finish
    // safe cancellation and restore the terminal before this wrapper exits.
    process.on('SIGINT', () => {});
    process.on('SIGTERM', () => child.kill('SIGTERM'));
    child.once('error', error => {
      console.error(`DORMANT could not start: ${error.message}`);
      process.exitCode = 1;
    });
    child.once('close', (code, signal) => {
      process.exitCode = code === null ? (signal === 'SIGINT' ? 130 : signal === 'SIGTERM' ? 143 : 1) : code;
    });
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}

if (require.main === module) main();
module.exports = { binaryFor, launch };
