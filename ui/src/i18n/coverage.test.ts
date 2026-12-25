import { expect, it } from 'vitest';
import catalog from './de.json';

// Every fixed text handed to t() or ui.say() has its German, so the German
// screen never shows English by accident and the English one never German.
const files = import.meta.glob(['../**/*.ts', '../**/*.svelte', '!../**/*.test.ts', '!../api/**', '!./**'], { query: '?raw', import: 'default', eager: true }) as Record<string, string>;

it('every fixed text has a German translation', () => {
  expect(Object.keys(files).length).toBeGreaterThan(200);
  const missing: string[] = [];
  const shown = [
    /\b(?:t|tr|tl|say)\(\s*(["'])((?:\\.|(?!\1).)*)\1/g,
    // Keypad titles, the notes beside a field and the sketcher's refusals are
    // translated where they are shown.
    /\bosk\.(?:number|text)\(\s*(["'])((?:\\.|(?!\1).)*)\1/g,
    /\bnote=(")([^"{]*)"/g,
    /\berror: (["'])((?:\\.|(?!\1).)*)\1/g,
  ];
  for (const [file, text] of Object.entries(files)) {
    for (const m of shown.flatMap((pattern) => [...text.matchAll(pattern)])) {
      const key = m[2]!.replace(/\\(.)/g, '$1');
      if (/[A-Za-z]{2}/.test(key) && (catalog as Record<string, string>)[key] === undefined) missing.push(`${file}: ${key}`);
    }
  }
  expect(missing).toEqual([]);
});

// The server says what is wrong with a tool as "tool: reason".
const rust = import.meta.glob('../../../crates/openlaser-prep/src/**/*.rs', { query: '?raw', import: 'default', eager: true }) as Record<string, string>;

it('every tool the server names has a German name', () => {
  const names = new Set(Object.values(rust).flatMap((text) => [...text.matchAll(/\bfeature\(\s*"([^"]+)"/g)].map((m) => m[1]!)));
  expect(names.size).toBeGreaterThan(12);
  expect([...names].filter((name) => (catalog as Record<string, string>)[name] === undefined)).toEqual([]);
});

it('no German text stands in the interface itself', () => {
  const fixed: string[] = [];
  for (const [file, text] of Object.entries(files)) {
    text.split('\n').forEach((line, at) => {
      const code = line.replace(/^\s*(?:\/\/|\*|\/\*|<!--).*$/, '').replace(/\s\/\/ .*$/, '');
      if (/[äöüÄÖÜß]/.test(code)) fixed.push(`${file}:${at + 1}: ${code.trim()}`);
    });
  }
  expect(fixed).toEqual([]);
});

it('no German text is used as a key', () => {
  const german = Object.keys(catalog).filter((key) => /[äöüÄÖÜß]/.test(key));
  expect(german).toEqual([]);
});
