import { spawn, spawnSync } from 'node:child_process';
import { terminateTree } from './process-tree.mjs';

const env = { ...process.env, MINI_DIARIUM_FONTS_DIR: '../fonts' };
const args = process.argv.slice(2);

const child = spawn('bun', ['x', 'tauri', ...args], {
  env,
  stdio: 'inherit',
  shell: process.platform === 'win32',
});

let childExited = false;
let terminating = false;

function terminateChild() {
  if (childExited || terminating || child.pid === undefined) return;
  terminating = true;

  if (process.platform === 'win32') {
    // `child` is the cmd.exe shell created by `spawn(..., { shell: true })`.
    // Kill its complete tree so Tauri's cargo watcher and Vite beforeDevCommand
    // cannot survive a Ctrl+C or a parent-process shutdown.
    // Absolute path (not a bare 'taskkill' PATH lookup) so a writable directory
    // earlier in PATH can't substitute a malicious binary (SonarCloud S4036).
    const taskkillPath = `${process.env.SystemRoot ?? 'C:\\Windows'}\\System32\\taskkill.exe`;
    spawnSync(taskkillPath, ['/pid', String(child.pid), '/t', '/f'], {
      stdio: 'inherit',
    });
  } else {
    // A signal to this wrapper alone does not reach Vite or the app; without this they keep
    // running and hold port 1420. (Ctrl+C in a terminal signals the whole process group.)
    terminateTree(child.pid);
  }
}

for (const signal of ['SIGINT', 'SIGTERM', 'SIGHUP']) {
  process.once(signal, terminateChild);
}
process.once('exit', terminateChild);

child.on('error', (error) => {
  childExited = true;
  console.error('Failed to start Tauri:', error);
  process.exitCode = 1;
});

child.on('exit', (code, signal) => {
  childExited = true;
  process.exitCode = code ?? (signal ? 1 : 0);
});
