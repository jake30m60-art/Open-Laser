import { t } from '../i18n/index';
import { quantity } from '../lib/units.svelte';
import { plural } from './format';
// The machining features as the tool bar shows them: which are on, their
// one-line state, and sensible values when switched on.
import type { Bridges, CommonEdges, Cooling, Features, FlyCut, Joints, Kerf, Lead, Leads } from '../api';
import { layerLabel } from './drawing-layers';
import { machined, offEverywhere, onAnywhere } from './selection-machining';
import type { MachiningPart } from '../api';

export interface Tool { id: string; short: string; name: string; desc: string; optional: boolean }

export const TOOLS: Tool[] = [
  { id: 'leads', short: t("Entry lead"), name: t("Entry lead"), desc: t("Keep pierce marks off the finished edge."), optional: true },
  { id: 'joints', short: t("Microjoints"), name: t("Microjoints"), desc: t("Leave small gaps to hold parts in place."), optional: true },
  { id: 'cooling', short: t("Cooling"), name: t("Cooling points"), desc: t("Pause at corners to reduce heat."), optional: true },
  { id: 'kerf', short: t("Kerf"), name: t("Kerf compensation"), desc: t("Offset cuts to allow for the beam width."), optional: true },
  { id: 'bridges', short: t("Bridges"), name: t("Bridges"), desc: t("Join contours with a channel."), optional: true },
  { id: 'common', short: t("Common edges"), name: t("Common edges"), desc: t("Cut selected shared edges once."), optional: true },
  { id: 'fly', short: t("Flying cut"), name: t("Flying cut"), desc: t("Cut straight edges on one line in a single pass, the laser off over the gaps."), optional: true },
  { id: 'order', short: t("Cut order"), name: t("Cutting order"), desc: t("Choose the sequence of cuts."), optional: false },
  { id: 'start', short: t("Start point"), name: t("Start point"), desc: t("Where each cut starts and which way it runs."), optional: false },
];
/** The exit lead with the overcut: the leads feature, as a tool of its own. */
export const LEADOUT: Tool = { id: 'leadout', short: t("Exit lead"), name: t("Exit lead and seam"), desc: t("Leave the edge before the beam goes off, and close the cut cleanly."), optional: true };

export const defaultLeads = (): Leads => ({ entry: { shape: 'line', length: 2, radius: 1, angle: 45 }, exit: { shape: 'line', length: 1, radius: 1, angle: 45 }, side: 'auto', closed_only: true, clearance: null, overrides: [] });
export const defaultJoints = (): Joints => ({ placement: { count: 2 }, width: 0.4, minimum_size: 40, outer_only: true, open_start: false, behaviour: 'laser_off', slow_speed: null, repierce: false });
export const defaultCooling = (): Cooling => ({ dwell: 300, placement: { automatic: { at_start: true, corners_below: 60 } } });
export const defaultKerf = (): Kerf => ({ width: 0.2, side: 'auto' });
export const defaultBridges = (): Bridges => ({ width: 2, connections: [] });
export const defaultCommon = (contours: number[]): CommonEdges => ({ contours: [...contours], tolerance: 0.01, allow_overcut: false });
export const defaultFly = (contours: number[]): FlyCut => ({ contours: [...contours], run_up: 3, overcut: 0, tolerance: 0.01, one_way: false, from_far_side: false, directions_reversed: false, circles: false, outlines: false, overlap: 0.3 });

export function isOn(features: Features, id: string): boolean {
  switch (id) {
    case 'leads': return features.leads !== null;
    case 'leadout': return !!features.leads?.exit || typeof features.seam === 'object';
    case 'joints': return features.joints !== null;
    case 'cooling': return features.cooling !== null;
    case 'kerf': return features.kerf !== null;
    case 'bridges': return features.bridges !== null;
    case 'common': return features.common !== null;
    case 'fly': return !!features.fly;
    default: return true;
  }
}

export function toggled(features: Features, id: string, contours: number[] = [], everywhere = false): Features {
  const f = { ...features };
  // For the whole job, off means off on every contour: layers and selections
  // with machining of their own lose it too, and on is the job's again.
  if (everywhere && (id === 'leads' || id === 'joints' || id === 'cooling' || id === 'kerf') && onAnywhere(features, id)) {
    offEverywhere(f, id);
    return f;
  }
  if (id === 'leads') f.leads = f.leads ? null : defaultLeads();
  if (id === 'joints') f.joints = f.joints ? null : defaultJoints();
  if (id === 'cooling') f.cooling = f.cooling ? null : defaultCooling();
  if (id === 'kerf') f.kerf = f.kerf ? null : defaultKerf();
  if (id === 'bridges') f.bridges = f.bridges ? null : defaultBridges();
  if (id === 'common') f.common = f.common ? null : defaultCommon(contours);
  // Undefined, not deleted: callers merge this into the draft's own features.
  if (id === 'fly') f.fly = f.fly ? undefined : defaultFly(contours);
  return f;
}

/** The words the operator reads for a choice the server names by enum. */
export const WORDS: Record<string, string> = {
  keep: 'As drawn', automatic: 'Automatic', manual: 'Manual',
  clockwise: 'Clockwise', counterclockwise: 'Counterclockwise', reverse: 'Reversed',
  as_drawn: 'As drawn', nearest: 'Shortest path', left_to_right: 'Left to right', right_to_left: 'Right to left', bottom_to_top: 'Bottom to top', top_to_bottom: 'Top to bottom',
  line: 'Line', arc: 'Arc', line_arc: 'Line and arc',
};
const title = (s: string) => t(WORDS[s] ?? s.replace(/_/g, ' '));

/** A length without needless zeros, for the few words on a button. */
const short = (mm: number): string => quantity(mm, 'mm').replace(/(\.\d*?)0+(?=\D|$)/, '$1').replace(/\.(?=\D|$)/, '');

/** A lead in a few words, short enough for its button: how long it is, or how round. */
const leadState = (lead: Lead | null | undefined): string =>
  !lead ? t("Off") : lead.shape === 'arc' ? t('Arc {0}', short(lead.radius)) : lead.shape === 'line' ? short(lead.length) : t('{0} + arc', short(lead.length));

/** What a tool is set to; `brief` fits the button in the machining bar. */
export function stateOf(features: Features, id: string, brief = false): string {
  switch (id) {
    case 'leads': return leadState(features.leads?.entry);
    case 'leadout': {
      const { seam } = features, lead = leadState(features.leads?.exit);
      if (!seam || typeof seam === 'string') return lead;
      const end = 'gap' in seam ? t('Gap {0}', short(seam.gap)) : t('Overcut {0}', short(seam.overcut));
      if (!features.leads?.exit) return end;
      return `${lead} · ${!brief ? end : 'gap' in seam ? t('Gap') : t('OC {0}', short(seam.overcut))}`;
    }
    case 'joints': {
      const j = features.joints; if (!j) return t("Off");
      const p = j.placement;
      if (brief && 'count' in p) return `${p.count} × ${short(j.width)}`;
      if (brief && 'spacing' in p) return t("every {0}", short(p.spacing));
      const n = 'count' in p ? t("{0} per contour", p.count) : 'spacing' in p ? t("every {0}", quantity(p.spacing, 'mm')) : 'across_x' in p ? t("{0} across X", p.across_x) : 'across_y' in p ? t("{0} across Y", p.across_y) : t("{0} placed", p.manual.length);
      return `${n} · ${quantity(j.width, 'mm')}`;
    }
    case 'cooling': { const c = features.cooling; if (!c) return t("Off"); return `${(c.dwell / 1000).toFixed(1)} s · ${'manual' in c.placement ? t("{0} placed", c.placement.manual.length) : t("corners")}`; }
    case 'kerf': { const k = features.kerf; return k ? `${quantity(k.width, 'mm')}` : t("Off"); }
    case 'bridges': { const b = features.bridges; return b ? `${b.connections.length} × ${quantity(b.width, 'mm')}` : t("Off"); }
    case 'common': { const c = features.common; return c ? brief ? plural(c.contours.length, 'contour') : `${plural(c.contours.length, 'contour')} · ${quantity(c.tolerance, 'mm')}` : t("Off"); }
    case 'fly': { const f = features.fly; return f ? brief ? plural(f.contours.length, 'contour') : t("{0} · run-up {1}", plural(f.contours.length, 'contour'), quantity(f.run_up, 'mm')) : t("Off"); }
    // What lies inside always comes first, but for an order picked by hand.
    case 'order': { const s = features.order.strategy; return typeof s !== 'string' ? t("Manual") : s === 'as_drawn' ? t("Inner first") : title(s); }
    case 'start': { const s = features.start; const at = s.spots.length ? t("{0} chosen", s.spots.length) : typeof s.position === 'string' ? title(s.position) : t("Manual"); return s.direction === 'keep' ? at : `${at} · ${title(s.direction)}`; }
    default: return '';
  }
}

/** The machining a tool sets: the entry and the exit lead are two tools of one. */
const partOf = (id: string): MachiningPart => (id === 'leadout' ? 'leads' : id) as MachiningPart;

/** Feedback includes the settings actually used by each layer. */
export function toolbarState(features: Features, id: string, layers: readonly string[]): string {
  const base=stateOf(features,id,true), part=partOf(id);
  if(!['leads','joints','cooling','kerf','start'].includes(part))return base;
  const own=(features.layers ?? []).filter(l=>layers.includes(l.name) && l.machining);
  const active=own.flatMap(l=>{
    const m=l.machining!;
    const view={...features,leads:m.leads,joints:m.joints,cooling:m.cooling,kerf:m.kerf,start:m.start,seam:m.seam};
    const state=stateOf(view,id,true);
    return isOn(view,id) && state!==base ? [layerLabel(l.name)+': '+state] : [];
  });
  // Selections with their own setting of this feature, as one line.
  // The seam goes with the start, but shows at the exit lead.
  const shows=(own: MachiningPart[]): MachiningPart[] => own.filter(p=>p===part || (id==='leadout' && p==='start'));
  const chosen=(features.contour_machining ?? []).filter(m=>shows(m.own).length>0);
  if(chosen.length){
    const count=chosen.reduce((n,m)=>n+m.contours.length,0);
    const states=[...new Set(chosen.map(m=>stateOf(machined(features,m.machining,shows(m.own)),id,true)))];
    active.push(t('Selection ({0})', count)+': '+states.join(', '));
  }
  return active.length ? active.join(' · ') : base;
}

export function toolbarOn(features: Features,id:string):boolean {
 if(isOn(features,id))return true;
 if(id==='leadout')return [...(features.layers ?? []).map(l=>l.machining),...(features.contour_machining ?? []).filter(m=>m.own.includes('leads')).map(m=>m.machining)].some(m=>!!m?.leads?.exit);
 return (id==='leads'||id==='joints'||id==='cooling'||id==='kerf') && onAnywhere(features,id);
}
