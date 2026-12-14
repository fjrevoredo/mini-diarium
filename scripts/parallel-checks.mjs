/**
 * Runs independent, read-only checks at the same time for `quick-check.js` and `pre-commit.js`.
 *
 * Each command starts without a shell. A shell would need quoting rules for every platform,
 * and Node warns (DEP0190) when it gets an argument list together with `shell: true`.
 */

import { spawn } from 'node:child_process';

/**
 * Returns the command that runs a package.json script with the package manager in use.
 *
 * `npm_execpath` is the path of the running package manager. It is an executable for Bun and
 * a JavaScript file for npm. A direct `node scripts/...` call does not set it.
 */
export function packageScript(name, env = process.env) {
  const manager = env.npm_execpath;
  if (!manager) return ['bun', 'run', name];
  if (/\.[cm]?js$/i.test(manager)) return [process.execPath, manager, 'run', name];
  return [manager, 'run', name];
}

/** Runs one command. It always resolves; a command that cannot start is a failure. */
export function runCommand([file, ...args], { cwd = process.cwd() } = {}) {
  return new Promise((resolve) => {
    const chunks = [];
    const child = spawn(file, args, { cwd, stdio: ['ignore', 'pipe', 'pipe'], windowsHide: true });
    child.stdout.on('data', (chunk) => chunks.push(chunk));
    child.stderr.on('data', (chunk) => chunks.push(chunk));
    child.on('error', (error) =>
      resolve({ success: false, output: `Could not start ${file}: ${error.message}` }),
    );
    // `close` and not `exit`: the output pipes can still hold data when the process exits.
    child.on('close', (code) =>
      resolve({ success: code === 0, output: Buffer.concat(chunks).toString('utf8') }),
    );
  });
}

/**
 * Starts every check at once and reports each result in list order, as soon as that result and
 * all results before it are ready.
 *
 * A check is `{ name, commands }`. The commands of one check run one after the other, and the
 * check fails when one of them fails.
 */
export async function runChecks(checks, onResult, { run = runCommand } = {}) {
  const pending = checks.map(async (check) => {
    const outputs = [];
    let success = true;
    for (const command of check.commands) {
      const result = await run(command);
      outputs.push(result.output);
      success &&= result.success;
    }
    return { ...check, success, output: outputs.join('') };
  });
  const results = [];
  for (const result of pending) {
    results.push(await result);
    onResult(results.at(-1));
  }
  return results;
}
