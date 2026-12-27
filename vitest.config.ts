import { availableParallelism } from 'node:os';
import { defineConfig, configDefaults } from 'vitest/config';
import solid from '@solidjs/vite-plugin';

// jsdom exposes a non-configurable location in a VM. UnoCSS loads its config
// through jiti, which assigns Node's require. Keep these two tests in forks.
const forkTests = [
  'vite.config.test.ts',
  'src/components/overlays/preferences/PreferencesDataTab.test.tsx',
];

export default defineConfig({
  plugins: [
    solid({
      refresh: false, // Disable HMR for tests
    }),
  ],
  test: {
    environment: 'jsdom',
    globals: true,
    // Limit simultaneous jsdom startups on large Windows hosts under load.
    maxWorkers: process.platform === 'win32' ? Math.min(8, availableParallelism()) : undefined,
    setupFiles: ['./src/test/setup.ts'],
    exclude: [
      ...configDefaults.exclude,
      'e2e/**',
      '.reference/**',
      '.claude/**',
      'tests/**',
      'scripts/**',
    ],
    projects: [
      // A VM per file keeps globals and mocks isolated. Only the forks project
      // should discover benchmarks, which Vitest expands once per project.
      { test: { name: 'app', pool: 'vmForks', exclude: forkTests, benchmark: { include: [] } } },
      { test: { name: 'forks', pool: 'forks', include: forkTests } },
    ],
    coverage: {
      provider: 'v8',
      reporter: ['text', 'json', 'html', 'lcov'],
      reportOnFailure: true,
      exclude: [
        'node_modules/',
        'src/test/',
        'src-tauri/',
        '**/*.d.ts',
        '**/*.config.*',
        '**/mockData.ts',
        'scripts/**',
      ],
      // Backstop thresholds ~4 pts below measured values (2026-07-08: stmt 80.43%, branch 65.95%, fn 84.06%, line 81.51%).
      // These guard against regressions; raise them as coverage improves.
      thresholds: {
        statements: 76,
        branches: 62,
        functions: 80,
        lines: 77,
      },
    },
  },
  server: {
    watch: {
      // Same exposure as vite.config.ts: Vite hands chokidar the repo root, and its
      // built-in ignore list does not cover the 40 GB Cargo `target/` tree that sits
      // there since the M1 workspace split. `vitest run` sets `server.watch = null`
      // so CI is unaffected, but `bun run test` (watch mode) would otherwise register
      // ~61k watch handles over build output. See
      // docs/archive/2026-08-21-tauri-dev-startup-slowness-rca.md.
      ignored: ['**/src-tauri/**', '**/target/**', '**/.agent-dev/**'],
    },
  },
  resolve: {
    // The test runner does not generate utility CSS for the app entry point.
    alias: { 'virtual:uno.css': '/src/test/uno.css' },
    conditions: ['development', 'browser'],
  },
});
