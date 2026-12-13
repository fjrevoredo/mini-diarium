import { existsSync, readFileSync, readdirSync, lstatSync, unlinkSync, mkdirSync } from 'node:fs';
import { resolve } from 'node:path';
import { root } from './doctor.mjs';
import { atomic, dir, guard, validId } from './session.mjs';

const history = resolve(dir, 'history');
export function recordStop(s) {
  guard(history);
  mkdirSync(history, { recursive: true });
  atomic(resolve(history, s.id + '.json'), {
    id: s.id,
    root,
    started: s.started,
    finished: Date.now(),
    readyMs: s.readyMs,
    mode: s.mode,
  });
}
// Never prune targets, journals, WebView profiles, or package-manager caches.
export function pruneHistory(folder, { root, days, apply, active }) {
  if (!Number.isInteger(days) || days < 0) throw new Error('invalid retention period');
  guard(folder);
  if (!existsSync(folder)) return [];
  const cutoff = Date.now() - days * 86400000;
  const eligible = [];
  for (const item of readdirSync(folder, { withFileTypes: true })) {
    const id = item.name.slice(0, -5);
    if (!item.isFile() || item.name !== id + '.json' || !validId(id) || id === active) continue;
    const path = resolve(folder, item.name);
    guard(path);
    let record;
    try {
      record = JSON.parse(readFileSync(path, 'utf8'));
    } catch {
      continue;
    }
    if (
      record.id !== id ||
      record.root !== root ||
      !Number.isFinite(record.finished) ||
      record.finished >= cutoff
    )
      continue;
    eligible.push(id);
    if (apply) unlinkSync(path);
  }
  return eligible;
}
function bytes(path) {
  const stat = lstatSync(path, { throwIfNoEntry: false });
  if (!stat || stat.isSymbolicLink()) return 0;
  if (stat.isFile()) return stat.size;
  if (!stat.isDirectory()) return 0;
  return readdirSync(path).reduce((total, child) => total + bytes(resolve(path, child)), 0);
}
export function resources(s, phase, opts) {
  const days = Number(opts.days ?? 14);
  const apply = !!opts.apply;
  const cachedBytes = {
    cargo: bytes(resolve(root, 'target')),
    vite: bytes(resolve(root, 'node_modules/.vite')),
  };
  return {
    phase,
    stale: phase === 'stale',
    cachedBytes,
    days,
    apply,
    history: pruneHistory(history, { root, days, apply, active: s?.id }),
  };
}
