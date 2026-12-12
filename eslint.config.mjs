// SPDX-License-Identifier: AGPL-3.0-only
// ESLint configuration for the repository's JavaScript: the browser
// receiver's page (crates/vitral-web/www) and the website's build scripts
// (website/scripts). A development tool only: nothing here is served.
//
// CI installs the pinned versions named in .github/workflows/ci.yml; to run
// it locally:
//
//   npm install --no-save --no-package-lock eslint@10.15.0 @eslint/js@10.0.1 globals@17.14.0
//   npx eslint
import js from '@eslint/js';
import globals from 'globals';

const www = 'crates/vitral-web/www';
// Only these files are linted; ESLint skips files that no entry names.
const linted = [`${www}/**/*.js`, 'website/scripts/**/*.mjs'];

export default [
  {
    // Built and generated files: the WebAssembly glue and the website's output.
    ignores: ['**/node_modules/', '**/dist/', 'target/', `${www}/pkg/`],
  },
  { ...js.configs.recommended, files: linted },
  {
    files: [`${www}/**/*.js`],
    languageOptions: {
      ecmaVersion: 'latest',
      sourceType: 'module',
      globals: globals.browser,
    },
  },
  {
    // The link and the receiver core run in a module worker.
    files: [`${www}/worker.js`],
    languageOptions: { globals: globals.worker },
  },
  {
    // The service worker is a classic script, registered without `type`.
    files: [`${www}/sw.js`],
    languageOptions: { sourceType: 'script', globals: globals.serviceworker },
  },
  {
    files: [`${www}/audio-worklet.js`],
    languageOptions: { globals: globals.audioWorklet },
  },
  {
    files: ['website/scripts/**/*.mjs'],
    languageOptions: {
      ecmaVersion: 'latest',
      sourceType: 'module',
      globals: globals.node,
    },
  },
  {
    files: linted,
    rules: {
      // An unused argument documents a callback's signature; prefix it with
      // `_` when it is deliberately ignored.
      'no-unused-vars': ['error', { argsIgnorePattern: '^_', caughtErrors: 'none' }],
    },
  },
];
