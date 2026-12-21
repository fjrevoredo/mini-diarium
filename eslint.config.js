import js from '@eslint/js';
import solid from 'eslint-plugin-solid';
import tseslint from 'typescript-eslint';

export default tseslint.config(
  js.configs.recommended,
  ...tseslint.configs.recommended,
  {
    files: ['**/*.{ts,tsx}'],
    plugins: {
      solid,
    },
    rules: {
      ...solid.configs['flat/typescript'].rules,
      complexity: ['warn', { max: 15, variant: 'classic' }],
      '@typescript-eslint/no-unused-vars': [
        'error',
        {
          argsIgnorePattern: '^_',
          varsIgnorePattern: '^_',
        },
      ],
    },
  },
  {
    files: ['src/**/*.{ts,tsx}'],
    ignores: ['src/components/ui/Dialog.tsx'],
    rules: {
      // Tauri replaces this function with one that returns a promise, which is always truthy.
      'no-restricted-properties': [
        'error',
        {
          object: 'window',
          property: 'confirm',
          message: 'Await confirmInApp from src/state/confirm-dialog instead.',
        },
      ],
      // Kobalte's own Dialog can take focus from a field while the user types in it.
      'no-restricted-imports': [
        'error',
        {
          paths: [
            {
              name: '@kobalte/core/dialog',
              message: 'Import Dialog from src/components/ui/Dialog instead.',
            },
          ],
        },
      ],
    },
  },
  {
    files: ['**/*.test.ts', '**/*.test.tsx', '**/*.spec.ts', '**/*.spec.tsx'],
    rules: {
      complexity: 'off',
    },
  },
  {
    ignores: ['dist', 'src-tauri'],
  },
);
