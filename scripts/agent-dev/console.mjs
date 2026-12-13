// Run inside the launcher's own hidden Windows console. Keep that console alive
// for rustc, Cargo and Vite, including after the calling shell has gone away.
import { spawnSync } from 'node:child_process';
import { openSync, closeSync } from 'node:fs';
import { resolve } from 'node:path';
import { cli, dir, config, validId } from './session.mjs';

const [runner, file, id] = process.argv.slice(2);
if (!validId(id) || runner !== cli || file !== config(id))
  throw new Error('invalid launcher arguments');
const fd = openSync(resolve(dir, 'dev.log'), 'w');
try {
  const result = spawnSync(process.execPath, [cli, 'dev', '--config', file], {
    stdio: ['ignore', fd, fd],
  });
  process.exitCode = result.status ?? 1;
} finally {
  closeSync(fd);
}
