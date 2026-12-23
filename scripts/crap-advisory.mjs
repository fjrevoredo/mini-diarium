// Local CRAP gate runner for scripts/pre-commit.js.
// Metric and policy logic stay in the pinned cargo-crap 0.6.1 analyzer and
// check-crap-gate.mjs. On Linux, the full-repository delta mirrors Linux CI
// directly. On Windows/macOS, comparing untouched files against the Linux
// baseline differs where cfg code differs, so we fail locally on:
//   1. Any new function in a changed .rs file with CRAP > 30, if the diff touches it
//   2. Any new function in a non-Linux-only cfg/module (e.g. #[cfg(windows)])
//      whose 0%-coverage Linux CRAP (CC^2 + CC) exceeds 30 (i.e. CC > 4)
//   3. Any modified existing function in a changed .rs file whose CRAP
//      regressed by more than epsilon (0.01), or whose CC increased in a
//      non-Linux-only cfg/module
import { spawnSync } from 'node:child_process';
import { existsSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { normalizeReport } from './normalize-crap-baseline.mjs';
import { findFunctionSpan, readRustSource } from './rust-function-span.mjs';

const DEFAULT_THRESHOLD = 30;
const DEFAULT_EPSILON = 0.01;
const HUNK_RE = /^@@ -\d+(?:,\d+)? \+(\d+)(?:,(\d+))? @@/;
const NON_LINUX_CFG_RE =
  /#!?\s*\[\s*cfg\s*\(\s*(?:windows|target_os\s*=\s*"(?:windows|macos)"|not\s*\(\s*(?:unix|target_os\s*=\s*"linux")\s*\))\s*\)\s*\]/;

const slash = (value) => value.replaceAll('\\', '/');

function toRepoRelative(filePath, root) {
  const normalized = slash(filePath);
  const prefix = slash(root).replace(/\/+$/, '') + '/';
  const matches =
    process.platform === 'win32'
      ? normalized.toLowerCase().startsWith(prefix.toLowerCase())
      : normalized.startsWith(prefix);
  return matches ? normalized.slice(prefix.length) : normalized.replace(/^\.\//, '');
}

/**
 * Parses `git diff --unified=0` into a Map of repo-relative `.rs` file path -> Set of changed
 * 1-based line numbers in the new file. A pure deletion between the lines N and N+1 is N + 0.5, so
 * it is inside a function only if both lines are.
 */
export function parseChangedRustLines(diffText) {
  const byFile = new Map();
  let currentFile = null;
  let newLine = 0;
  let inHunk = false;

  const ensure = (file) => {
    if (!byFile.has(file)) byFile.set(file, new Set());
    return byFile.get(file);
  };

  for (const raw of diffText.split(/\r?\n/)) {
    if (raw.startsWith('diff --git ') || raw.startsWith('diff --cc ')) {
      currentFile = null;
      inHunk = false;
      continue;
    }
    if (!inHunk && raw.startsWith('+++ ')) {
      const target = raw.slice(4);
      if (target === '/dev/null') {
        currentFile = null;
      } else {
        const rel = slash(target.replace(/^[ab]\//, ''));
        currentFile = rel.endsWith('.rs') ? rel : null;
        if (currentFile) ensure(currentFile);
      }
      continue;
    }
    if (raw.startsWith('@@')) {
      const match = raw.match(HUNK_RE);
      if (match) {
        inHunk = true;
        newLine = parseInt(match[1], 10);
        const newCount = match[2] === undefined ? 1 : parseInt(match[2], 10);
        // Pure deletion hunk: record the gap so the enclosing function is still marked touched.
        if (currentFile && newCount === 0 && newLine > 0) {
          ensure(currentFile).add(newLine + 0.5);
        }
      }
      continue;
    }
    if (!inHunk || !currentFile) continue;
    if (raw.startsWith('+')) {
      ensure(currentFile).add(newLine);
      newLine++;
    } else if (!raw.startsWith('-') && !raw.startsWith('\\') && raw !== '') {
      newLine++;
    }
  }
  return byFile;
}

/**
 * Collects changed `.rs` files and their changed line numbers relative to `baseRef`
 * (including staged, unstaged, and untracked `.rs` files).
 */
export function getLocalChangedRustFiles(root, baseRef = 'origin/master') {
  const byFile = new Map();
  const tryDiff = (ref) =>
    spawnSync('git', ['diff', '--unified=0', '--no-color', ref], { // NOSONAR — developer-controlled PATH: known toolchain executable
      cwd: root,
      encoding: 'utf8',
    });

  let diff = tryDiff(baseRef);
  if (diff.status !== 0 && baseRef !== 'HEAD') {
    diff = tryDiff('HEAD');
  }
  if (diff.status === 0 && diff.stdout) {
    for (const [file, lines] of parseChangedRustLines(diff.stdout)) {
      byFile.set(file, lines);
    }
  }

  const untracked = spawnSync('git', ['ls-files', '--others', '--exclude-standard', '--', '*.rs'], { // NOSONAR — developer-controlled PATH: known toolchain executable
    cwd: root,
    encoding: 'utf8',
  });
  if (untracked.status === 0 && untracked.stdout) {
    for (const raw of untracked.stdout.split(/\r?\n/)) {
      const rel = slash(raw.trim());
      if (rel && rel.endsWith('.rs') && !byFile.has(rel)) {
        byFile.set(rel, null); // null = entire file is new/untracked
      }
    }
  }

  return byFile;
}

/**
 * Checks whether a Rust source file is compiled only on non-Linux targets (e.g. Windows or macOS),
 * either via an inner `#![cfg(...)]` attribute or a parent `#[cfg(...)] mod <stem>;` declaration.
 */
export function isNonLinuxRustFile(root, relPath) {
  const absPath = path.join(root, relPath);
  if (existsSync(absPath)) {
    const head = readFileSync(absPath, 'utf8').split(/\r?\n/).slice(0, 25);
    for (const line of head) {
      if (line.trimStart().startsWith('#![') && NON_LINUX_CFG_RE.test(line)) {
        return true;
      }
    }
  }

  const normalized = slash(relPath);
  const parsed = path.posix.parse(normalized);
  const stem = parsed.name === 'mod' ? path.posix.basename(parsed.dir) : parsed.name;
  const parentDir = parsed.name === 'mod' ? path.posix.dirname(parsed.dir) : parsed.dir;
  if (!stem || !parentDir || parentDir === '.') return false;

  const candidates = [
    path.posix.join(parentDir, 'mod.rs'),
    `${parentDir}.rs`,
    path.posix.join(parentDir, 'lib.rs'),
    path.posix.join(parentDir, 'main.rs'),
  ];
  const modDeclRe = new RegExp(`^\\s*(?:pub(?:\\([^)]*\\))?\\s+)?mod\\s+${stem}\\s*;`);

  for (const candidate of candidates) {
    const candidateAbs = path.join(root, candidate);
    if (!existsSync(candidateAbs)) continue;
    const lines = readFileSync(candidateAbs, 'utf8').split(/\r?\n/);
    for (let i = 0; i < lines.length; i++) {
      if (!modDeclRe.test(lines[i])) continue;
      for (let j = i - 1; j >= 0; j--) {
        const trimmed = lines[j].trim();
        if (!trimmed || trimmed.startsWith('//')) continue;
        if (trimmed.startsWith('#[')) {
          if (NON_LINUX_CFG_RE.test(trimmed)) return true;
          continue;
        }
        break;
      }
    }
  }
  return false;
}

/**
 * Checks whether a function at 1-based `lineNumber` has a non-Linux `#[cfg(...)]` attribute
 * immediately above its declaration.
 */
export function isNonLinuxRustFunction(root, relPath, lineNumber) {
  const absPath = path.join(root, relPath);
  if (!existsSync(absPath)) return false;
  const lines = readFileSync(absPath, 'utf8').split(/\r?\n/);
  for (let i = Math.min(lineNumber - 2, lines.length - 1); i >= 0; i--) {
    const trimmed = lines[i].trim();
    if (!trimmed || trimmed.startsWith('//')) continue;
    if (trimmed.startsWith('#[')) {
      if (NON_LINUX_CFG_RE.test(trimmed)) return true;
      continue;
    }
    break;
  }
  return false;
}

/**
 * Evaluates a `cargo-crap` delta-v2 report for blocking local failures.
 *
 * - On Linux (`platform === 'linux'`): mirrors Linux CI directly (whole-repository).
 * - On Windows/macOS: scopes blocking failures to changed `.rs` files and adds the
 *   non-Linux-cfg worst-case 0%-coverage check (`CC^2 + CC <= threshold`), while
 *   reporting cross-OS baseline differences in untouched files/functions separately.
 */
export function evaluateLocalCrapDelta({
  delta,
  baseline,
  root,
  platform = process.platform,
  changedRustFiles,
  threshold = DEFAULT_THRESHOLD,
  epsilon = DEFAULT_EPSILON,
}) {
  const blocking = [];
  const crossOsNoise = [];

  if (platform === 'linux') {
    for (const entry of delta.entries) {
      if (entry.status === 'new' && entry.crap > threshold) {
        blocking.push({
          file: toRepoRelative(entry.file, root),
          line: entry.line,
          function: entry.function,
          reason: `new function CRAP ${entry.crap.toFixed(2)} > ${threshold} (CC=${entry.cyclomatic})`,
        });
      } else if (entry.status !== 'new' && entry.delta > epsilon) {
        blocking.push({
          file: toRepoRelative(entry.file, root),
          line: entry.line,
          function: entry.function,
          reason: `regressed CRAP ${entry.baseline_crap.toFixed(3)} -> ${entry.crap.toFixed(3)} (+${entry.delta.toFixed(3)} > ${epsilon})`,
        });
      }
    }
    return { blocking, crossOsNoise };
  }

  // Build baseline cyclomatic lookup by (relFile, function) for non-Linux CC-increase detection.
  const baselineCc = new Map();
  if (baseline && Array.isArray(baseline.entries)) {
    for (const entry of baseline.entries) {
      const rel = toRepoRelative(entry.file, root);
      const key = `${rel}::${entry.function}`;
      const prev = baselineCc.get(key);
      if (prev === undefined || entry.cyclomatic > prev) {
        baselineCc.set(key, entry.cyclomatic);
      }
    }
  }

  // Group entries by relative file and sort by line for the approximate span below.
  const entriesByFile = new Map();
  for (const entry of delta.entries) {
    const rel = toRepoRelative(entry.file, root);
    if (!entriesByFile.has(rel)) entriesByFile.set(rel, []);
    entriesByFile.get(rel).push(entry);
  }
  for (const list of entriesByFile.values()) {
    list.sort((a, b) => a.line - b.line);
  }

  const nonLinuxFileCache = new Map();
  const isFileNonLinux = (rel) => {
    if (!nonLinuxFileCache.has(rel)) {
      nonLinuxFileCache.set(rel, isNonLinuxRustFile(root, rel));
    }
    return nonLinuxFileCache.get(rel);
  };

  const rustSourceCache = new Map();
  const rustSource = (rel) => {
    if (!rustSourceCache.has(rel)) {
      const absPath = path.join(root, rel);
      rustSourceCache.set(rel, existsSync(absPath) ? readRustSource(readFileSync(absPath, 'utf8')) : null);
    }
    return rustSourceCache.get(rel);
  };

  for (const [rel, entries] of entriesByFile) {
    const fileChanged = changedRustFiles.has(rel);
    const changedLines = changedRustFiles.get(rel); // Set<number> | null (entire file) | undefined

    for (let i = 0; i < entries.length; i++) {
      const entry = entries[i];
      const nextLine = i + 1 < entries.length ? entries[i + 1].line : Infinity;

      if (!fileChanged) {
        if (
          (entry.status === 'new' && entry.crap > threshold) ||
          (entry.status !== 'new' && entry.delta > epsilon)
        ) {
          crossOsNoise.push({ file: rel, line: entry.line, function: entry.function });
        }
        continue;
      }

      const nonLinux = isFileNonLinux(rel) || isNonLinuxRustFunction(root, rel, entry.line);

      // Check if any diff line falls inside this function's span.
      let fnTouched = changedLines === null;
      if (!fnTouched && changedLines) {
        // Without readable source, use a wide approximation: a false alarm is better than a miss.
        const span = findFunctionSpan(rustSource(rel), entry.line) ?? {
          start: Math.max(1, entry.line - 3),
          end: nextLine - 0.5,
        };
        for (const ln of changedLines) {
          if (ln >= span.start && ln <= span.end) {
            fnTouched = true;
            break;
          }
        }
      }

      if (entry.status === 'new') {
        // 'new' means "not in the Linux baseline". An untouched function that Linux never compiles
        // is always in that state, so only a function that the diff touches can be really new.
        if (!fnTouched) {
          if (entry.crap > threshold) {
            crossOsNoise.push({ file: rel, line: entry.line, function: entry.function });
          }
          continue;
        }
        if (entry.crap > threshold) {
          blocking.push({
            file: rel,
            line: entry.line,
            function: entry.function,
            reason: `new function CRAP ${entry.crap.toFixed(2)} > ${threshold} (CC=${entry.cyclomatic})`,
          });
          continue;
        }
        if (nonLinux) {
          const worstCrap = entry.cyclomatic * entry.cyclomatic + entry.cyclomatic;
          if (worstCrap > threshold) {
            blocking.push({
              file: rel,
              line: entry.line,
              function: entry.function,
              reason: `non-Linux cfg function has CC=${entry.cyclomatic} -> Linux 0%-coverage CRAP ${worstCrap} > ${threshold} (keep CC <= 4)`,
            });
          }
        }
        continue;
      }

      if (fnTouched) {
        if (entry.delta > epsilon) {
          blocking.push({
            file: rel,
            line: entry.line,
            function: entry.function,
            reason: `modified function regressed CRAP ${entry.baseline_crap.toFixed(3)} -> ${entry.crap.toFixed(3)} (+${entry.delta.toFixed(3)} > ${epsilon})`,
          });
        } else if (nonLinux) {
          const prevCc = baselineCc.get(`${rel}::${entry.function}`);
          if (prevCc !== undefined && entry.cyclomatic > prevCc) {
            blocking.push({
              file: rel,
              line: entry.line,
              function: entry.function,
              reason: `modified non-Linux cfg function increased CC ${prevCc} -> ${entry.cyclomatic} (will regress Linux 0%-coverage CRAP)`,
            });
          }
        }
      } else if (entry.delta > epsilon) {
        crossOsNoise.push({ file: rel, line: entry.line, function: entry.function });
      }
    }
  }

  return { blocking, crossOsNoise };
}

export function runCrapAdvisory({
  root,
  freshCoverage,
  run,
  platform = process.platform,
  changedRustFiles,
}) {
  const skipped = (message) => ({ kind: 'skipped', message });
  const problem = (message) => ({ kind: 'tool-error', message });
  if (!freshCoverage) {
    return skipped(
      'CRAP check skipped (no successful same-run backend coverage; existing lcov is stale input)',
    );
  }
  const version = run('cargo crap --version', 'Checking cargo-crap', { cwd: root, silent: true });
  if (!version.success) {
    return skipped('CRAP check skipped (install cargo-crap 0.6.1 for the local CRAP gate)');
  }
  if (version.output.trim() !== 'cargo-crap 0.6.1') {
    return skipped(
      `CRAP check skipped (version mismatch: expected cargo-crap 0.6.1, found ${version.output.trim()})`,
    );
  }
  try {
    const baseline = JSON.parse(readFileSync(joinPath(root, 'ci/crap-baseline.json'), 'utf8'));
    const input = normalizeReport(baseline, { root, forComparison: true });
    writeFileSync(joinPath(root, 'crap-baseline-input.json'), JSON.stringify(input, null, 2) + '\n');
    // A previous diagnostic must not become this run's policy input.
    rmSync(joinPath(root, 'crap-delta.json'), { force: true });
    const analyzer = run(
      'cargo crap --workspace --lcov src-tauri/lcov.info --baseline crap-baseline-input.json --format json --sort file --missing pessimistic --epsilon 0.01 --exclude "**/tests.rs" --exclude "**/test_support.rs" --output crap-delta.json',
      'CRAP analysis',
      { cwd: root },
    );
    if (!analyzer.success) return problem('CRAP gate input/tool failure: analyzer failed');
    const policy = run(
      'node scripts/check-crap-gate.mjs --report crap-delta.json',
      'CRAP policy validation',
      { cwd: root, silent: platform !== 'linux' },
    );
    if (!policy.success && policy.error?.status !== 1) {
      return problem('CRAP gate input/tool failure: missing or invalid delta report');
    }

    const deltaPath = joinPath(root, 'crap-delta.json');
    if (!existsSync(deltaPath)) {
      return policy.success
        ? { kind: 'pass', message: 'CRAP gate verdict: PASS' }
        : {
            kind: 'fail',
            message: 'CRAP policy gate failed',
            offenders: [],
          };
    }

    const delta = JSON.parse(readFileSync(deltaPath, 'utf8'));
    const changed =
      changedRustFiles ?? (platform === 'linux' ? new Map() : getLocalChangedRustFiles(root));
    const { blocking, crossOsNoise } = evaluateLocalCrapDelta({
      delta,
      baseline,
      root,
      platform,
      changedRustFiles: changed,
    });

    if (blocking.length > 0) {
      const details = blocking.map((item) => `  ${item.file}:${item.line} ${item.function} — ${item.reason}`);
      return {
        kind: 'fail',
        offenders: blocking,
        details,
        message: `CRAP policy gate FAILED: ${blocking.length} violation(s) would fail Linux CI`,
      };
    }

    if (crossOsNoise.length > 0) {
      return {
        kind: 'pass',
        message: `CRAP gate PASS on changed files (${crossOsNoise.length} cross-OS baseline difference(s) in untouched files/functions ignored locally)`,
      };
    }

    return {
      kind: 'pass',
      message:
        platform === 'linux'
          ? 'CRAP policy gate PASS (whole-function, repository-wide)'
          : 'CRAP gate PASS on changed files (blocking comparison is Linux CI)',
    };
  } catch (error) {
    return problem(`CRAP gate input/tool failure: ${error.message}`);
  }
}

function joinPath(root, rel) {
  return path.join(root, rel);
}
