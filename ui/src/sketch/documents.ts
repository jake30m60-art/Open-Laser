import { isSketch, type Sketch } from './model';
export type SketchTarget='new'|'add'|'replace';
/** A sketch kept by name. `remote` marks one only the server has in full;
 *  `updated` is when the server last saved it. `sourcePart` is the part last
 *  cut from it, `savedPart` the one of the parts lists it belongs to. */
export type SketchDocument={id:string;name:string;sketch:Sketch;target:SketchTarget;sourcePart?:string;savedPart?:string;jobKey?:string;folder?:string|null;updated?:number;remote?:boolean};
export function readDocuments(value:string|null): SketchDocument[] {
 try { const entries=JSON.parse(value ?? '[]'); if(!Array.isArray(entries))return [];
 return entries.filter((d:Partial<SketchDocument>)=>d && typeof d.id==='string' && typeof d.name==='string' && isSketch(d.sketch) && ['new','add','replace'].includes(d.target ?? '')); }catch{return [];}
}
