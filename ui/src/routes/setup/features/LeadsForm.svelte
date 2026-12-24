<script lang="ts">
  import { t } from '../../../i18n/index';

  // Lead-ins and lead-outs: the open tab picks which one is edited.
  import Chips from '../../../components/params/Chips.svelte';
  import Stepper from '../../../components/params/Stepper.svelte';
  import Toggle from '../../../components/params/Toggle.svelte';
  import { defaultLeads } from '../../../lib/features';
  import { plural } from '../../../lib/format';
  import type { Features, Lead, Leads } from '../../../api';
  import type { SetFeatures } from './form';

  let { features, on, tab, selectedContours, set, whole = false }: {
    /** Editing the whole job, not a layer's or a selection's own. */
    whole?: boolean;
    features: Features;
    on: boolean;
    /** 0 edits the lead-in, 1 the lead-out. */
    tab: number;
    /** The contours these leads are for; none for a layer's or the job's. */
    selectedContours: number[];
    set: SetFeatures;
  } = $props();

  const SHAPES = [['line', t('Line')], ['arc', 'Arc'], ['line_arc', t('Line and arc')]] as const;
  const SIDES = [['auto', t('Auto')], ['inside', t('Inside')], ['outside', t('Outside')]] as const;
  const defaultLead = (): Lead => ({ shape: 'line', length: 2, radius: 1, angle: 45 });
  // The seam belongs with the lead-out, where Mlaser keeps it. It can be
  // set without any lead.
  const SEAMS = [['seal', t('Seal')], ['gap', 'Gap'], ['overcut', t('Overcut')]] as const;
  const seamKind = $derived(typeof features.seam === 'string' ? 'seal' : 'gap' in features.seam ? 'gap' : 'overcut');
  const setSeam = (v: string) => set((f) => { f.seam = v === 'seal' ? 'seal' : v === 'gap' ? { gap: 0.5 } : { overcut: 1 }; });
  const setSeamLength = (v: number) => set((f) => { f.seam = seamKind === 'gap' ? { gap: v } : { overcut: v }; });

  const leads = $derived(features.leads ?? defaultLeads());
  const role = $derived(tab === 0 ? 'entry' : 'exit');
  const alone = $derived(selectedContours.length > 0);
  const chosen = $derived(new Set(selectedContours));
  /** The lead as cut: one dragged on the drawing goes over the setting. */
  const lead = $derived((alone && leads[role] && leads.overrides.find((o) => o[role] && chosen.has(o.location.contour))?.[role]) || leads[role]);

  /** Layers and selections with their own leads that lack this one. */
  const shadowed = $derived(whole && leads[role] ? [...(features.layers ?? []).map(x => x.machining), ...(features.contour_machining ?? []).map(m => m.machining)]
    .filter(m => m?.leads && !m.leads[role]).length : 0);
  function switchLead(v: boolean): void {
    set((f) => {
      const l = f.leads ?? defaultLeads();
      if (tab === 0) l.entry = v ? defaultLead() : null;
      else l.exit = v ? defaultLead() : null;
      f.leads = l;
      // Job-wide, the switch also reaches layers and selections that keep
      // their own leads; they would otherwise hide it.
      if (whole) {
        const own = [...(f.layers ?? []).map(x => x.machining), ...(f.contour_machining ?? []).map(m => m.machining)];
        for (const m of own) if (m?.leads) m.leads[role] = v ? (m.leads[role] ?? defaultLead()) : null;
      }
    });
  }
  /** Changes the lead on the open tab. */
  function edit(change: (l: Lead) => void): void {
    if (!lead) return;
    const next = structuredClone($state.snapshot(lead)) as Lead, which = role, contours = chosen;
    change(next);
    set((f) => {
      f.leads![which] = next;
      // Leads of these contours that were dragged on the drawing follow.
      if (contours.size) f.leads!.overrides = f.leads!.overrides
        .map((o) => (contours.has(o.location.contour) ? { ...o, [which]: null } : o)).filter((o) => o.entry || o.exit);
    });
  }
  const setShape = (v: string) => edit((l) => { l.shape = v as Lead['shape']; });
  const setLength = (v: number) => edit((l) => { l.length = v; });
  const setRadius = (v: number) => edit((l) => { l.radius = v; });
  const setAngle = (v: number) => edit((l) => { l.angle = v; });
  const setSide = (v: string) => set((f) => { f.leads!.side = v as Leads['side']; });
  const setClosedOnly = (v: boolean) => set((f) => { f.leads!.closed_only = v; });
  /** Inside holes, leads shorten to keep their free end this far off the contour. */
  const setClearance = (v: number) => set((f) => { f.leads!.clearance = Math.max(0, v); });
  function resetOverrides(): void {
    set(f => { f.leads!.overrides = []; });
  }
</script>

{#if shadowed}
  <p class="muted">{t("{0} layers or selections keep their own leads without this one.", shadowed)}</p>
  <button class="btn btn-soft" disabled={!on} onclick={() => switchLead(true)}>{t("Add it there too")}</button>
{/if}
{#if lead}
<div class="stack" class:off={!on && tab === 1}>
  <Chips label={t("Shape")} options={SHAPES} current={lead.shape} disabled={!on} apply={setShape} />
  {#if lead.shape !== 'arc'}<Stepper label={t("Length")} min={0.1} max={200} value={lead.length} unit="mm" step={0.5} disabled={!on} apply={setLength} />{/if}
  {#if lead.shape !== 'line'}<Stepper label={t("Arc radius")} min={0.1} max={100} value={lead.radius} unit="mm" step={0.5} disabled={!on} apply={setRadius} />{/if}
  <Stepper label={lead.shape === 'arc' ? t('Arc sweep') : t('Angle')} min={lead.shape === 'line' ? 0 : 1} max={lead.shape === 'line' ? 180 : 359} value={lead.angle} unit="°" step={15} disabled={!on} apply={setAngle} />
  <!-- The side of single contours is chosen with them; one set for good can be freed here. -->
  {#if !alone || leads.side !== 'auto'}<Chips label={t("Side")} options={SIDES} current={leads.side} disabled={!on} apply={setSide} />{/if}
  <Toggle label={t("Closed contours only")} value={leads.closed_only} disabled={!on} apply={setClosedOnly} />
  <Stepper label={t("Distance to the contour")} value={leads.clearance ?? 0.5} unit="mm" step={0.1} disabled={!on} apply={setClearance} />
  <p class="muted lead-note">{t("In holes too small for the lead, it is shortened so its start keeps this distance from the contour.")}</p>
</div>
{/if}
{#if tab === 1}
  <Chips label={t("Where the cut meets its start")} options={SEAMS} current={seamKind} apply={setSeam} />
  {#if typeof features.seam !== 'string'}
    {@const seam = features.seam}
    <Stepper label={'gap' in seam ? t('Gap') : t('Overcut')} value={'gap' in seam ? seam.gap : seam.overcut} unit="mm" step={0.1} apply={setSeamLength} />
  {/if}
{/if}
{#if !alone && leads.overrides?.length}
  <p class="muted" style="font-size:var(--t-sm)">{t('{0} with individual lead settings', plural(leads.overrides.length, 'contour'))}</p>
  <button class="btn btn-ghost" disabled={!on} onclick={resetOverrides}>{t("Reset all individual leads")}</button>
{/if}

<style>
  .off { opacity: .45; }
  .lead-note { font-size: var(--t-sm); margin: 0 0 6px; }
</style>
