import { expect, it } from 'vitest';
import css from '../app.css?raw';

// An icon the style sheet does not know shows as a filled square.
const files = import.meta.glob(['../**/*.ts', '../**/*.svelte', '!../**/*.test.ts', '!../api/**'], { query: '?raw', import: 'default', eager: true }) as Record<string, string>;

it('every icon used is drawn', () => {
  const missing = Object.entries(files).flatMap(([file, text]) =>
    [...text.matchAll(/(?:\bic |icon: ?|icon=)["'{]*(?:ic )?(ic-[a-z0-9-]+)(?![-\w{$])/g)]
      .map((m) => m[1]!)
      .filter((icon) => !icon.endsWith('-') && !css.includes(`.${icon} {`))
      .map((icon) => `${file}: ${icon}`));
  expect(missing).toEqual([]);
});
