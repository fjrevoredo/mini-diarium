#!/usr/bin/env node

import { packageScript, runChecks } from './parallel-checks.mjs';

const COLORS = {
  reset: '\x1b[0m',
  red: '\x1b[31m',
  green: '\x1b[32m',
  yellow: '\x1b[33m',
  cyan: '\x1b[36m',
  bold: '\x1b[1m',
};

function log(message, color = 'reset') {
  console.log(`${COLORS[color]}${message}${COLORS.reset}`);
}

const checks = [
  { name: 'TypeScript', script: 'type-check' },
  { name: 'ESLint', script: 'lint', fix: 'bun run lint:fix' },
  { name: 'Prettier', script: 'format:check', fix: 'bun run format' },
  {
    name: 'Locales',
    script: 'validate:locales',
    fix: 'add missing keys to src/i18n/locales/*.json',
  },
  { name: 'UI error sanitization', script: 'check:ui-errors' },
  { name: 'Build paths', script: 'check:build-paths' },
  { name: 'Donation addresses', script: 'check:donation-addresses' },
  { name: 'Test runners', script: 'check:test-runners' },
  { name: 'Rust toolchain pins', script: 'check:rust-toolchain' },
].map((check) => ({ ...check, commands: [packageScript(check.script)] }));

log('⚡ Running quick checks (no tests)...', 'cyan');
console.log();

const results = await runChecks(checks, ({ name, success, output }) => {
  log(`${name}... ${success ? '✓' : '✗'}`, success ? 'green' : 'red');
  if (!success) console.log(output);
});

// Summary
console.log();
const failed = results.filter((result) => !result.success);
if (failed.length === 0) {
  log('🎉 All checks passed!', 'green');
  log('Run "bun run pre-commit" for full checks including tests.', 'cyan');
} else {
  log(`❌ ${failed.length} check(s) failed: ${failed.map(({ name }) => name).join(', ')}`, 'red');
  for (const { fix } of failed) if (fix) log(`  Fix: ${fix}`, 'yellow');
  process.exitCode = 1;
}
