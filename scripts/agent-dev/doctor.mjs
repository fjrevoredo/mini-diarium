import { existsSync, readFileSync, readdirSync, realpathSync, statfsSync } from 'node:fs';
import { resolve, dirname } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { spawnSync } from 'node:child_process';
import { isDeepStrictEqual } from 'node:util';
import { PLUGIN_SKILLS } from '../sync-skills.js';

export const root = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
export const tools = {
  vite: 'node_modules/vite/bin/vite.js',
  tauri: 'node_modules/@tauri-apps/cli/tauri.js',
  playwright: 'node_modules/@playwright/test/index.js',
};
export const missingTools = (exists = existsSync) =>
  Object.keys(tools).filter((k) => !exists(resolve(root, tools[k])));
export function manifestMatches(pkg, npm, bun) {
  return ['dependencies', 'devDependencies', 'optionalDependencies'].every((k) =>
    [npm, bun].every((lock) => isDeepStrictEqual(pkg[k] ?? {}, lock[k] ?? {})),
  );
}
const read = (file) => readFileSync(resolve(root, file), 'utf8');
function output(cmd, ...args) {
  const p = spawnSync(cmd, args, {
    cwd: root,
    windowsHide: true,
    encoding: 'utf8',
    timeout: 15000,
    env: { ...process.env, RUSTUP_AUTO_INSTALL: '0', GIT_OPTIONAL_LOCKS: '0' },
  });
  return p.status === 0 ? p.stdout.trimEnd() : null;
}
function mirrorIssues() {
  const issues = [];
  for (const entry of readdirSync(resolve(root, '.agents/skills'), { withFileTypes: true })) {
    if (!entry.isDirectory()) continue;
    for (const name of ['.pi', '.claude']) {
      if (name === '.claude' && PLUGIN_SKILLS.has(entry.name)) continue;
      const dest = resolve(root, name, 'skills', entry.name);
      if (
        !existsSync(dest) ||
        realpathSync(dest) !== realpathSync(resolve(root, '.agents/skills', entry.name))
      )
        issues.push(name + '/' + entry.name);
    }
  }
  return issues;
}
export function doctor() {
  const checks = [];
  const failureStatus = (warn) => (warn ? 'warning' : 'fail');
  const check = (name, ok, detail, fix, warn = false) =>
    checks.push({
      name,
      status: ok ? 'pass' : failureStatus(warn),
      detail,
      ...(!ok && { fix }),
    });
  const git = (...args) => output('git', ...args);
  const revision = git('rev-parse', 'HEAD');
  const dirty = git('status', '--porcelain', '--untracked-files=normal');
  check(
    'checkout',
    revision && dirty !== null,
    {
      root,
      branch: git('branch', '--show-current') || 'detached',
      revision,
      dirty: dirty?.split(/\r?\n/).filter(Boolean),
    },
    'Run git status in a Fenmark checkout.',
  );
  const ci = read('.github/workflows/ci.yml');
  const rust = read('rust-toolchain.toml').match(/channel\s*=\s*"([^"]+)"/)?.[1];
  for (const [name, expected] of Object.entries({
    node: ci.match(/node-version: (\d+)/)?.[1],
    bun: ci.match(/bun-version: ([\d.]+)/)?.[1],
    cargo: rust,
    rustc: rust,
    git: null,
  })) {
    const version = output(name, '--version')?.match(/\d{1,6}\.\d{1,6}\.\d{1,6}/)?.[0];
    const ok = version && (!expected || (version + '.').startsWith(expected + '.'));
    check(
      name,
      ok,
      { version, expected },
      'Select ' + name + ' ' + (expected ?? 'on PATH') + ' then run ' + name + ' --version.',
      !!version,
    );
  }
  const missing = missingTools();
  check('local runners', !missing.length, missing, 'bun install --frozen-lockfile');
  let agree = false;
  try {
    const bun = JSON.parse(
      read('bun.lock').replace(/("(?:[^"\\]|\\.)*")|,(?=\s*[}\]])/g, (_, str) => str ?? ''),
    );
    agree = manifestMatches(
      JSON.parse(read('package.json')),
      JSON.parse(read('package-lock.json')).packages[''],
      bun.workspaces[''],
    );
  } catch {
    /* report a missing or unreadable manifest without printing file contents */
  }
  check(
    'direct dependency declarations',
    agree,
    agree,
    'Follow .agents/skills/sync-lockfiles/SKILL.md.',
  );
  const hook = git('config', '--get', 'core.hooksPath');
  check(
    'hook',
    hook === '.githooks' && existsSync(resolve(root, '.githooks/pre-commit')),
    hook === '.githooks',
    'Review shared Git settings before bun run hooks:install.',
    true,
  );
  const mirrors = mirrorIssues();
  check('skill mirrors', !mirrors.length, mirrors, 'bun run sync-skills', true);
  const metadata = JSON.parse(
    output('cargo', 'metadata', '--no-deps', '--offline', '--locked', '--format-version', '1') ||
      '{}',
  );
  const names =
    metadata.packages
      ?.filter((p) => metadata.workspace_members.includes(p.id))
      .map((p) => p.name) ?? [];
  check(
    'workspace',
    ['mini-diarium', 'mini-diarium-core', 'mini-diarium-crypto'].every((n) => names.includes(n)),
    names,
    'Run cargo metadata --offline --locked --no-deps --format-version 1 at the workspace root.',
  );
  const disk = statfsSync(root);
  check(
    'free bytes',
    disk.bavail > 0,
    disk.bavail * disk.bsize,
    'Free space on the checkout drive.',
  );
  // Only the Windows desktop launcher (agent:dev:*) needs these.
  const windows = process.platform === 'win32';
  if (windows) {
    const ps = (script) =>
      output('powershell.exe', '-NoProfile', '-NonInteractive', '-Command', script);
    const runtime = ps(
      String.raw`Get-ItemProperty 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\*','HKCU:\SOFTWARE\Microsoft\EdgeUpdate\Clients\*' -ErrorAction SilentlyContinue | Where-Object name -Match WebView2 | Select-Object -First 1 -ExpandProperty pv`,
    );
    check(
      'WebView2',
      runtime,
      runtime || null,
      'Install the Windows WebView2 Runtime and reopen PowerShell.',
    );
    const listeners = ps(
      'ConvertTo-Json -Compress -InputObject @(Get-NetTCPConnection -State Listen -ErrorAction Stop | Where-Object LocalPort -in 1420,1421,9222 | Select-Object LocalPort,OwningProcess)',
    );
    check(
      'default ports',
      listeners === '[]',
      listeners ? JSON.parse(listeners) : null,
      'Inspect Get-NetTCPConnection -State Listen and select unused ports.',
      !!listeners,
    );
  }
  return {
    checks,
    shell: windows
      ? 'Use Windows PowerShell for the launcher. From WSL use Windows commands via cmd.exe /c. Git Bash needs MSYS_NO_PATHCONV=1 for /c.'
      : 'Run commands as written. In WSL over a Windows checkout, see Execution Environment in CLAUDE.md. The agent:dev launcher is Windows only.',
  };
}
if (process.argv[1] && pathToFileURL(process.argv[1]).href === import.meta.url) {
  const result = doctor();
  console.log(JSON.stringify(result));
  if (result.checks.some((c) => c.status === 'fail')) process.exitCode = 1;
}
