import { isSketch, type Sketch } from './model';
export type SketchTarget='new'|'add'|'replace';
/** A sketch kept by name. `remote` marks one only the server has in full;
 *  `updated` is when the server last saved it, `unsent` marks a browser's
 *  copy it does not have yet. `sourcePart` is the part last cut from it,
 *  `savedPart` the one of the parts lists it belongs to. */
export type SketchDocument={id:string;name:string;sketch:Sketch;target:SketchTarget;sourcePart?:string;savedPart?:string;jobKey?:string;folder?:string|null;updated?:number;unsent?:boolean;remote?:boolean};
/** Whether two values read the same as JSON, whatever the order of their keys. */
function alike(a: unknown, b: unknown): boolean {
  if (!a || !b || typeof a !== 'object' || typeof b !== 'object') return (a ?? null) === (b ?? null);
  const x = a as Record<string, unknown>, y = b as Record<string, unknown>;
  return Array.isArray(a) === Array.isArray(b) && [...new Set([...Object.keys(x), ...Object.keys(y)])].every((key) => alike(x[key], y[key]));
}
/** Whether two copies of a sketch hold the same, whenever they were saved. */
export const sameDocument = (a: SketchDocument, b: SketchDocument): boolean =>
  alike({ ...a, updated: 0, unsent: false, remote: false }, { ...b, updated: 0, unsent: false, remote: false });
export function readDocuments(value:string|null): SketchDocument[] {
 try { const entries=JSON.parse(value ?? '[]'); if(!Array.isArray(entries))return [];
 return entries.filter((d:Partial<SketchDocument>)=>d && typeof d.id==='string' && typeof d.name==='string' && isSketch(d.sketch) && ['new','add','replace'].includes(d.target ?? '')); }catch{return [];}
}
