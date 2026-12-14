#!/usr/bin/env node
/**
 * Checks that every `dtolnay/rust-toolchain` step in `.github/workflows/` installs the
 * channel that `rust-toolchain.toml` pins.
 *
 * rustup reads `rust-toolchain.toml` on every cargo call in the repo. When a workflow
 * installs another channel, the job downloads two toolchains and uses only the pinned one.
 * A step without a `toolchain:` input is a violation too, because the action then installs
 * its own default (`stable`).
 *
 * Run: node scripts/check-rust-toolchain-sync.mjs
 * Exit 0 = in sync. Exit 1 = drift found, or the scan found nothing to check.
 */

import { readdirSync, readFileSync, realpathSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const ACTION = /^\s*(?:-\s+)?uses:\s*["']?dtolnay\/rust-toolchain@/;

/** Returns the `channel` value of a rust-toolchain.toml file. */
export function parseChannel(toml) {
  const match = /^\s*channel\s*=\s*["']([^"']+)["']/m.exec(toml);
  if (!match) throw new Error('rust-toolchain.toml has no channel');
  return match[1];
}

const indentOf = (line) => line.length - line.trimStart().length;

/** Returns `{ line, toolchain }` per action step; `toolchain` is null when the input is absent. */
export function findToolchainSteps(workflow) {
  const lines = workflow.split(/\r?\n/);
  const steps = [];

  lines.forEach((line, index) => {
    if (!ACTION.test(line)) return;

    let start = index;
    while (start > 0 && !/^\s*-\s/.test(lines[start])) start -= 1;
    const stepIndent = indentOf(lines[start]);

    let toolchain = null;
    for (let i = start; i < lines.length; i += 1) {
      const isBlank = lines[i].trim() === '';
      if (i > start && !isBlank && indentOf(lines[i]) <= stepIndent) break;
      const match = /^\s*toolchain:\s*(?:"([^"]*)"|'([^']*)'|([^\s#]+))/.exec(lines[i]);
      if (match) toolchain = match[1] ?? match[2] ?? match[3];
    }
    steps.push({ line: index + 1, toolchain });
  });

  return steps;
}

/** Compares `{ name: content }` workflows with the pinned channel. */
export function checkSync(toml, workflows) {
  const channel = parseChannel(toml);
  const violations = [];
  let checked = 0;

  for (const [name, content] of Object.entries(workflows)) {
    for (const { line, toolchain } of findToolchainSteps(content)) {
      checked += 1;
      if (toolchain !== channel) {
        violations.push(
          `${name}:${line}: toolchain is ${toolchain ?? 'not set'}, expected "${channel}"`,
        );
      }
    }
  }
  return { channel, checked, violations };
}

function main() {
  const root = fileURLToPath(new URL('..', import.meta.url));
  const dir = join(root, '.github', 'workflows');
  const workflows = Object.fromEntries(
    readdirSync(dir)
      .filter((name) => /\.ya?ml$/.test(name))
      .map((name) => [name, readFileSync(join(dir, name), 'utf8')]),
  );
  const toml = readFileSync(join(root, 'rust-toolchain.toml'), 'utf8');
  const { channel, checked, violations } = checkSync(toml, workflows);

  if (checked === 0) {
    console.error('[rust-toolchain] no dtolnay/rust-toolchain step found; update this guard');
    process.exit(1);
  }
  if (violations.length > 0) {
    for (const violation of violations) console.error(`[rust-toolchain] ${violation}`);
    process.exit(1);
  }
  console.log(`✓ ${checked} workflow Rust toolchain pins match rust-toolchain.toml (${channel}).`);
}

// import.meta.url has links resolved and argv[1] has not, so resolve argv[1] before comparing.
if (process.argv[1] && import.meta.url === pathToFileURL(realpathSync(process.argv[1])).href) {
  main();
}
