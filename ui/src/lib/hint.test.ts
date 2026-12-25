import { expect, it } from 'vitest';
import css from '../app.css?raw';

// The hint over the drawing lets taps through to it, but not those on its Cancel.
it('a button in the hint over the drawing takes the tap', () => {
  expect(css).toMatch(/\.hint \{[^}]*pointer-events: none/);
  expect(css).toMatch(/\.hint button \{[^}]*pointer-events: auto/);
});
