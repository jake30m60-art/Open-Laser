import { describe, expect, it } from 'vitest';
import { isOn, stateOf, toggled, toolbarOn, toolbarState } from './features';
import type { Features } from '../api';

describe('toggled', () => {
  it('switches a flying cut off again when merged into the draft', () => {
    // Callers merge the result with Object.assign, which keeps deleted keys.
    const features = { common: null } as unknown as Features;
    Object.assign(features, toggled(features, 'fly', [1, 2]));
    expect(isOn(features, 'fly')).toBe(true);
    Object.assign(features, toggled(features, 'fly'));
    expect(isOn(features, 'fly')).toBe(false);
    expect(JSON.parse(JSON.stringify(features)).fly).toBeUndefined();
  });
});

it('reports a layer entry lead when the job default is off',()=>{
 const f={leads:null,layers:[{name:'Cut',mode:'cut',machining:{leads:{entry:{shape:'line',length:2}}}}]} as unknown as Features;
 expect(toolbarState(f,'leads',['Cut'])).toContain('Cut contours:');
 expect(toolbarState(f,'leads',['Cut'])).not.toBe('Off');
});

it('keeps the seam and the joints short on the button',()=>{
 const exit={shape:'line',length:3,radius:1,angle:45};
 const f=(seam:unknown,on=true)=>({leads:{entry:null,exit:on?exit:null},seam}) as unknown as Features;
 expect(stateOf(f({overcut:2}),'leadout')).toBe('3 mm · Overcut 2 mm');
 expect(toolbarState(f({overcut:2}),'leadout',[])).toBe('3 mm · OC 2 mm');
 expect(toolbarState(f({gap:0.5}),'leadout',[])).toBe('3 mm · Gap');
 expect(toolbarState(f({overcut:2},false),'leadout',[])).toBe('Overcut 2 mm');
 const joints={joints:{placement:{count:4},width:0.4}} as unknown as Features;
 expect(toolbarState(joints,'joints',[])).toBe('4 × 0.4 mm');
});

it('shows the entry and the exit lead each with its own state',()=>{
 const lead=(length:number)=>({shape:'line',length,radius:1,angle:45});
 const f={leads:{entry:lead(3),exit:null}} as unknown as Features;
 expect(toolbarState(f,'leads',[])).toBe('3 mm');
 expect([toolbarState(f,'leadout',[]),toolbarOn(f,'leadout'),toolbarOn(f,'leads')]).toEqual(['Off',false,true]);
 const own={...f,contour_machining:[{contours:[4],own:['leads'],machining:{leads:{entry:null,exit:lead(7)}}}]} as unknown as Features;
 expect(toolbarState(own,'leadout',[])).toContain('7');
 expect(toolbarOn(own,'leadout')).toBe(true);
});

it('names the cutting order as it runs',()=>{
 const order=(strategy:unknown)=>stateOf({order:{strategy,inner_first:false}} as unknown as Features,'order');
 expect([order('as_drawn'),order('nearest'),order({manual:[1,0]})]).toEqual(['Inner first','Shortest path','Manual']);
});
