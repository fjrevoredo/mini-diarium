#!/usr/bin/env node

import { execSync } from 'child_process';
import { existsSync, statSync } from 'fs';
import { removeCoverageObjects } from './clean-coverage-objects.mjs';
import { runCrapAdvisory } from './crap-advisory.mjs';
import { packageScript, runChecks } from './parallel-checks.mjs';

const COLORS = {
  reset: '\x1b[0m',
  red: '\x1b[31m',
  green: '\x1b[32m',
  yellow: '\x1b[33m',
  blue: '\x1b[34m',
  cyan: '\x1b[36m',
  bold: '\x1b[1m',
};

function log(message, color = 'reset') {
  console.log(`${COLORS[color]}${message}${COLORS.reset}`);
}

function header(message) {
  console.log();
  log(`━━━ ${message}`, 'bold');
}

function success(message) {
  log(`✓ ${message}`, 'green');
}

function error(message) {
  log(`✗ ${message}`, 'red');
}

function warning(message) {
  log(`⚠ ${message}`, 'yellow');
}

function run(command, description, options = {}) {
  const { cwd = process.cwd(), silent = false } = options;

  try {
    const output = execSync(command, {
      cwd,
      encoding: 'utf8',
      stdio: silent ? 'pipe' : 'inherit',
    });
    return { success: true, output };
  } catch (err) {
    return {
      success: false,
      output: err.stdout || err.stderr || err.message,
      error: err
    };
  }
}

// [name, package script, message on success, message on failure]
const SCRIPT_CHECKS = [
  ['TypeScript', 'type-check', 'No type errors', 'Type errors found'],
  ['ESLint', 'lint', 'No linting errors', 'Linting errors found'],
  ['Prettier', 'format:check', 'All files properly formatted', 'Formatting issues found (run: bun run format)'],
  ['Locales', 'validate:locales', 'All locale files match the canonical English key set', 'Locale files are missing or contain extra keys'],
  ['UI Error Sanitization', 'check:ui-errors', 'No raw UI error display patterns', 'Raw UI error display patterns found (wrap with mapTauriError)'],
  ['Stale Build Paths', 'check:build-paths', 'No stale pre-workspace build paths', 'Stale pre-workspace build paths found (the workspace root owns target/)'],
  ['Donation Addresses', 'check:donation-addresses', 'Donation addresses are valid and consistent', 'Donation address drift or invalid checksum (crypto sent to a wrong address is lost)'],
  ['Test Runner Ownership', 'check:test-runners', 'Every test file belongs to a gated runner', 'Test files found that no runner executes'],
  ['Rust Toolchain Pins', 'check:rust-toolchain', 'Workflow Rust toolchains match rust-toolchain.toml', 'Workflow Rust toolchain differs from rust-toolchain.toml'],
  // node:test suites; Vitest excludes scripts/**.
  ['Script Tests', 'test:scripts', 'All script tests passed', 'Script tests failed'],
];

const STATIC_CHECKS = [
  ...SCRIPT_CHECKS.map(([name, script, passMessage, failMessage]) => ({
    name,
    commands: [packageScript(script)],
    passMessage,
    failMessage,
  })),
  {
    // These pure policy and path tests are blocking; local score comparisons are advisory.
    name: 'CRAP Policy Self-Tests',
    commands: [
      [process.execPath, 'scripts/normalize-crap-baseline.mjs', '--self-test'],
      [process.execPath, 'scripts/check-crap-gate.mjs', '--self-test'],
    ],
    passMessage: 'CRAP path and policy self-tests passed',
    failMessage: 'CRAP path or policy self-test failed',
  },
];

const results = {
  passed: [],
  failed: [],
  warnings: [],
};

async function main() {
  log('🔍 Running pre-commit checks...', 'cyan');

  // 1-5. Independent, read-only checks. They run at the same time; the steps after this wave
  // stay in order, because Vitest and the Rust suite each need the whole machine (a loaded
  // machine makes UI tests time out) and the last gates read the coverage files they write.
  await runChecks(STATIC_CHECKS, ({ name, passMessage, failMessage, success: ok, output }) => {
    header(name);
    if (ok) {
      success(passMessage);
      results.passed.push(name);
    } else {
      console.log(output);
      error(failMessage);
      results.failed.push(name);
    }
  });

  // 6. Frontend Tests (with coverage)
  header('Frontend Tests');
  const frontendTest = run('bun run test:coverage', 'Running tests with coverage');
  if (frontendTest.success) {
    success('All frontend tests passed');
    results.passed.push('Frontend Tests');
  } else {
    error('Frontend tests failed');
    results.failed.push('Frontend Tests');
  }

  // 7. Backend Tests (Rust) — with coverage when cargo-llvm-cov is available
  header('Backend Tests (Rust)');
  const cargoPath = 'src-tauri';
  let freshBackendCoverage = false;
  if (existsSync(cargoPath)) {
    const hasCov = run('cargo llvm-cov --version', 'Checking cargo-llvm-cov', { silent: true });
    if (hasCov.success) {
      removeCoverageObjects(process.cwd());
      const coverageStartedAt = Date.now();
      const backendCov = run(
        // --workspace covers the mini-diarium-core crate too; lcov lands at src-tauri/lcov.info.
        'cargo llvm-cov nextest --workspace --lcov --output-path lcov.info',
        'Running Rust tests with coverage',
        { cwd: cargoPath },
      );
      if (backendCov.success) {
        const lcovPath = 'src-tauri/lcov.info';
        if (existsSync(lcovPath)) {
          const lcov = statSync(lcovPath);
          freshBackendCoverage = lcov.size > 0 && lcov.mtimeMs > coverageStartedAt;
        }
        success('All backend tests passed (coverage written)');
        results.passed.push('Backend Tests');
      } else {
        error('Backend tests failed');
        results.failed.push('Backend Tests');
      }
    } else {
      warning('cargo-llvm-cov not installed — running plain cargo test (backend coverage skipped)');
      results.warnings.push('Backend coverage skipped (install cargo-llvm-cov for patch gating)');
      const backendTest = run('cargo test --workspace --quiet', 'Running Rust tests', { cwd: cargoPath });
      if (backendTest.success) {
        success('All backend tests passed');
        results.passed.push('Backend Tests');
      } else {
        error('Backend tests failed');
        results.failed.push('Backend Tests');
      }
    }
  } else {
    warning('Backend directory not found, skipping');
    results.warnings.push('Backend tests skipped');
  }

  // 7b. Local CRAP policy gate (whole-repo on Linux; changed-file + non-Linux cfg worst-case on Windows/macOS).
  header('CRAP Policy Gate');
  const crapResult = runCrapAdvisory({ root: process.cwd(), freshCoverage: freshBackendCoverage, run });
  if (crapResult.kind === 'pass') {
    success(crapResult.message);
    results.passed.push('CRAP Policy Gate');
  } else if (crapResult.kind === 'fail') {
    for (const line of crapResult.details ?? []) {
      log(line, 'red');
    }
    error(crapResult.message);
    results.failed.push('CRAP Policy Gate');
  } else {
    warning(crapResult.message);
    results.warnings.push(crapResult.message);
  }

  // 8. Rust Clippy
  if (existsSync(cargoPath)) {
    header('Rust Clippy');
    const clippy = run('cargo clippy --workspace --all-targets --quiet -- -D warnings', 'Running clippy', { cwd: cargoPath });
    if (clippy.success) {
      success('No clippy warnings');
      results.passed.push('Rust Clippy');
    } else {
      error('Clippy warnings found');
      results.failed.push('Rust Clippy');
    }
  }

  // 9. Rust Format Check
  if (existsSync(cargoPath)) {
    header('Rust Format Check');
    const rustfmt = run('cargo fmt --all --check', 'Checking Rust formatting', { cwd: cargoPath });
    if (rustfmt.success) {
      success('All Rust files properly formatted');
      results.passed.push('Rust Format');
    } else {
      error('Rust formatting issues found (run: cargo fmt)');
      results.failed.push('Rust Format');
    }
  }

  // 10. Build check (optional, can be slow)
  // Uncomment if you want to check if the build works
  // header('Build Check');
  // const build = run('bun run build', 'Building', { silent: true });
  // if (build.success) {
  //   success('Build successful');
  //   results.passed.push('Build');
  // } else {
  //   error('Build failed');
  //   results.failed.push('Build');
  // }

  // 11. Patch Coverage (local Codecov mirror — fails if <80% of new/changed lines)
  header('Patch Coverage (Codecov mirror)');
  const hasFrontendCov = existsSync('coverage/lcov.info');
  const hasBackendCov = existsSync('src-tauri/lcov.info');
  if (!hasFrontendCov && !hasBackendCov) {
    warning('No lcov files found — skipping patch coverage gate');
    results.warnings.push('Patch coverage skipped (no lcov)');
  } else {
    const gate = run('node scripts/check-diff-coverage.mjs --working-tree', 'Diff coverage >= 80%');
    if (gate.success) {
      success('Patch coverage meets 80% threshold');
      results.passed.push('Patch Coverage');
    } else {
      error('Patch coverage below 80% — add tests for the uncovered new lines listed above');
      results.failed.push('Patch Coverage');
    }
  }

  // Summary
  console.log();
  log('━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━', 'bold');
  header('SUMMARY');

  if (results.passed.length > 0) {
    log(`\n✓ Passed (${results.passed.length}):`, 'green');
    results.passed.forEach(item => log(`  • ${item}`, 'green'));
  }

  if (results.failed.length > 0) {
    log(`\n✗ Failed (${results.failed.length}):`, 'red');
    results.failed.forEach(item => log(`  • ${item}`, 'red'));
  }

  if (results.warnings.length > 0) {
    log(`\n⚠ Warnings (${results.warnings.length}):`, 'yellow');
    results.warnings.forEach(item => log(`  • ${item}`, 'yellow'));
  }

  console.log();
  log('━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━', 'bold');

  if (results.failed.length === 0) {
    log('\n🎉 All checks passed! Ready to commit.', 'green');
    console.log();
    process.exit(0);
  } else {
    log('\n❌ Some checks failed. Please fix the issues before committing.', 'red');
    console.log();

    // Quick fix suggestions
    log('Quick fixes:', 'cyan');
    if (results.failed.includes('ESLint')) {
      log('  • Run: bun run lint:fix', 'cyan');
    }
    if (results.failed.includes('Prettier')) {
      log('  • Run: bun run format', 'cyan');
    }
    if (results.failed.includes('Rust Format')) {
      log('  • Run: cd src-tauri && cargo fmt', 'cyan');
    }
    console.log();

    process.exit(1);
  }
}

main().catch(err => {
  error(`Unexpected error: ${err.message}`);
  process.exit(1);
});
