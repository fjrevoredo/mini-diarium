// Finds the descendants of a process on macOS and Linux, so a wrapper can stop a whole tree.
import { spawnSync } from 'node:child_process';

/** Returns the descendant PIDs of `rootPid`, children before grandchildren. */
export function descendantPids(psOutput, rootPid) {
  const children = new Map();
  for (const line of psOutput.split('\n')) {
    const match = /^\s*(\d+)\s+(\d+)\s*$/.exec(line);
    if (!match) continue;
    const parent = Number(match[2]);
    if (!children.has(parent)) children.set(parent, []);
    children.get(parent).push(Number(match[1]));
  }
  const found = new Set();
  const queue = [rootPid];
  while (queue.length > 0) {
    for (const pid of children.get(queue.shift()) ?? []) {
      if (pid === rootPid || found.has(pid)) continue;
      found.add(pid);
      queue.push(pid);
    }
  }
  return [...found];
}

/** Sends SIGTERM to `rootPid` and to every descendant that exists now. */
export function terminateTree(rootPid) {
  // Absolute path, not a PATH lookup (SonarCloud S4036). Without `ps`, only the root is stopped.
  const ps = spawnSync('/bin/ps', ['-A', '-o', 'pid=,ppid='], { encoding: 'utf8' });
  const descendants = ps.status === 0 ? descendantPids(ps.stdout, rootPid) : [];
  for (const pid of [rootPid, ...descendants]) {
    try {
      process.kill(pid, 'SIGTERM');
    } catch (error) {
      if (error.code !== 'ESRCH') throw error; // ESRCH: the process ended first
    }
  }
}
