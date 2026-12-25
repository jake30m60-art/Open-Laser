// The drawing's layers on screen: the colour each draws in, and machining seen
// from one layer. A layer's machining of its own lives in the features'
// layer table, so editing it is a features edit like any other.
import { t } from '../i18n/index';
import type { DraftLayer, Features, Fill, Layer, Machining } from '../api';
import { couponLayer } from './coupon-labels';

/** The layer that holds the plain cuts of several of the file's layers:
 *  `CUTS` in the server's layers.rs. */
export const CUTS = 'Cut';

/** What the screens call a layer: by its name in the file, or in the
 *  operator's language when OpenLaser named it: the cuts put together, an
 *  engraving layer, a calibration test's cut. */
export function layerLabel(name: string): string {
  if (name === CUTS) return t('Cut contours');
  const engraving = name.match(/^(?:Engraving( \d+)?|Gravur( \d+))$/);
  if (engraving) return `${t('Engraving')}${engraving[1] ?? engraving[2] ?? ''}`;
  return couponLayer(name) ?? name;
}

/** A name for one more engraving layer: "Engraving 2". */
export function newEngravingLayer(layers: ReadonlyArray<{ name: string }>): string {
  const names = new Set(layers.map((l) => l.name));
  const named = (number: number) => `${t('Engraving')} ${number}`;
  let number = 1;
  while (names.has(named(number))) number++;
  return named(number);
}

/** Whether a layer's name says it is folded along or engraved: cut through,
 *  it deserves a second look. */
export const seldomCut = (name: string): boolean =>
  /BEND|BIEG|FALZ|FOLD|GRAV|MARK|ETCH|SCORE|RITZ/i.test(name) && !/CUT|SCHNITT|SCHNEID/i.test(name);

/** Colours for layers the file leaves uncoloured, by name after the first,
 *  which draws in the screen's cut colour; distinct on light and dark, and
 *  never the selection's orange. */
export const PALETTE = ['#3b82f6', '#d946ef', '#eab308', '#06b6d4', '#ef4444', '#8b5cf6', '#84cc16', '#ec4899', '#14b8a6'];

const hex = ([r, g, b]: [number, number, number]) => `#${[r, g, b].map((c) => c.toString(16).padStart(2, '0')).join('')}`;

/** The colour a layer draws in; null draws in the screen's cut colour.
 *  White and black from a file read as the screen's own ink, which a light
 *  or dark screen would otherwise lose. */
export function layerColor(layers: readonly DraftLayer[], name: string): string | null {
  const layer = layers.find((l) => l.name === name);
  if (!layer) return null;
  if (layer.color) {
    const grey = Math.max(...layer.color) - Math.min(...layer.color) < 24;
    const level = Math.max(...layer.color);
    // White or black, as DXF layers often are, reads as no colour: such
    // layers take the palette below, so each still looks its own.
    if (!(grey && (level > 230 || level < 40))) return hex(layer.color);
  }
  // By name, so reordering or colouring the others leaves this one's colour.
  // The cuts put together come first: they are what is cut.
  const first = (n: string) => Number(n !== CUTS);
  const at = layers.map((l) => l.name).sort((a, b) => first(a) - first(b) || a.localeCompare(b)).indexOf(name);
  return at === 0 ? null : PALETTE[(at - 1) % PALETTE.length]!;
}

/** A layer's colour for a swatch: its own, else the screen's cut colour. */
export const swatchColor = (layers: readonly DraftLayer[], name: string): string => layerColor(layers, name) ?? 'var(--cut)';

/** The machining features a layer can have its own of. */
export const LAYER_MACHINING = ['leads', 'joints', 'cooling', 'kerf', 'start'] as const;

const BARE: Machining = { leads: null, joints: null, cooling: null, kerf: null, start: { position: 'keep', direction: 'keep', spots: [] }, seam: 'seal' };

/** The features as one layer's contours see them: its own machining over the
 *  job's, keeping the job's picked places; a mark without its own has none. */
export function scoped(features: Features, layer: string | null): Features {
  const entry = layer ? features.layers?.find((l) => l.name === layer) : undefined;
  const own = entry?.machining ?? (entry?.mode === 'mark' ? BARE : null);
  if (!own) return features;
  return {
    ...features,
    leads: own.leads ? { ...own.leads, overrides: features.leads?.overrides ?? [] } : null,
    joints: own.joints, cooling: own.cooling, kerf: own.kerf,
    start: { ...own.start, spots: features.start.spots }, seam: own.seam,
  };
}

/** Whether the layer has machining of its own. */
export const hasOwn = (features: Features, layer: string): boolean =>
  !!features.layers?.find((l) => l.name === layer)?.machining;

/** The layer table with every layer, in `order`, so adding one entry never
 *  moves a layer ahead of the others. */
function table(features: Features, order: readonly string[]): Layer[] {
  return order.map((name) => features.layers?.find((l) => l.name === name) ?? { name, mode: 'cut', color: null, machining: null });
}

/** Writes `view`'s machining to the layer as its own; none gives it back to the job. */
export function setOwn(features: Features, layer: string, view: Features | null, order: readonly string[]): void {
  const layers = table(features, order);
  const entry = layers.find((l) => l.name === layer);
  if (!entry) return;
  const fill = entry.machining?.fill;
  entry.machining = view && {
    leads: view.leads ? { ...view.leads, overrides: [] } : null,
    joints: view.joints, cooling: view.cooling, kerf: view.kerf,
    start: { ...view.start, spots: [] }, seam: view.seam,
    ...(fill ? { fill } : {}),
  };
  features.layers = layers;
}

/** A marked layer's scan fill, or none. A layer without machining of its
 *  own gets the bare machining a mark has, with the fill. */
export function setFill(features: Features, layer: string, fill: Fill | null, order: readonly string[]): void {
  const layers = table(features, order);
  const entry = layers.find((l) => l.name === layer);
  if (!entry) return;
  const machining: Machining = entry.machining ?? structuredClone(BARE);
  if (fill) machining.fill = fill;
  else delete machining.fill;
  entry.machining = machining;
  features.layers = layers;
}

export const defaultFill = (): Fill => ({ spacing: 0.1, angle: 0, run_up: 3, outline: true, bidirectional: true, scan_offset: 0, passes: 1, pass_angle: 0, pass_shift: 0 });
