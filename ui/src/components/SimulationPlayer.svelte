<script lang="ts">
  // The simulation's player, in the place of the machine's Start, Pause and
  // Stop: play, one cut back or on, anywhere in the program, and how fast.
  import { t } from '../i18n/index';
  import { simulation as play } from '../lib/simulation.svelte';
  import type { Timeline } from '../lib/timeline';

  let { timeline }: { timeline: Timeline | null } = $props();
  const SPEEDS = [1, 2, 5, 10, 20];
  const whole = $derived(timeline?.seconds ?? 0);
  const ended = $derived(whole > 0 && play.time >= whole);
  const clock = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`;

  $effect(() => {
    if (!play.playing || !whole) return;
    let before = performance.now();
    let frame = requestAnimationFrame(function tick(now) {
      // A window that was hidden goes on where it was instead of leaping.
      const passed = Math.min(100, now - before) / 1000;
      before = now;
      play.time = Math.min(whole, play.time + passed * play.speed);
      if (play.time >= whole) play.playing = false;
      else frame = requestAnimationFrame(tick);
    });
    return () => cancelAnimationFrame(frame);
  });

  function toggle(): void {
    if (ended) play.time = 0;
    play.playing = !play.playing;
  }
  /** To where the cut before or after begins; into a cut, back to its own start first. */
  function step(on: boolean): void {
    const starts = timeline?.starts ?? [];
    play.time = on ? (starts.find((at) => at > play.time + 0.01) ?? whole)
      : (starts.filter((at) => at < play.time - 0.3 * play.speed).at(-1) ?? 0);
  }
  // It waits while the slider is held.
  let waiting = false;
  function hold(): void { waiting = play.playing; play.playing = false; }
  function release(): void { if (waiting) play.playing = true; waiting = false; }
</script>

<div class="player">
  <div class="track">
    <span>{clock(play.time)}</span>
    <input type="range" min="0" max={whole || 1} step="any" aria-label={t('Simulation position')} disabled={!whole}
      style:--played="{whole ? (play.time / whole) * 100 : 0}%" bind:value={play.time}
      onpointerdown={hold} onpointerup={release} onpointercancel={release} />
    <span>{clock(whole)}</span>
  </div>
  <div class="keys">
    <button class="btn btn-ghost" disabled={!whole} title={t('Previous cut')} aria-label={t('Previous cut')} onclick={() => step(false)}><i class="ic ic-step-back"></i></button>
    <button class="btn play" disabled={!whole} onclick={toggle}><i class="ic {play.playing ? 'ic-pause' : 'ic-play'}"></i>{t(play.playing ? 'Pause' : ended ? 'Play again' : 'Play')}</button>
    <button class="btn btn-ghost" disabled={!whole} title={t('Next cut')} aria-label={t('Next cut')} onclick={() => step(true)}><i class="ic ic-step-on"></i></button>
    <div class="seg" role="group" aria-label={t('Playback speed')}>
      {#each SPEEDS as speed}<button class:on={play.speed === speed} aria-pressed={play.speed === speed} onclick={() => (play.speed = speed)}>{speed}×</button>{/each}
    </div>
  </div>
</div>

<style>
  .player { display:grid; gap:6px; padding:10px 16px 14px; }
  .track { display:flex; align-items:center; gap:14px; font-size:var(--t-base); font-weight:600; font-variant-numeric:tabular-nums; }
  input { flex:1; min-width:0; height:44px; margin:0; background:transparent; appearance:none; cursor:pointer; }
  input:disabled { cursor:default; opacity:.5; }
  input::-webkit-slider-runnable-track { height:10px; border-radius:5px; background:linear-gradient(to right, var(--sim) var(--played), var(--line-2) var(--played)); }
  input::-moz-range-track { height:10px; border-radius:5px; background:linear-gradient(to right, var(--sim) var(--played), var(--line-2) var(--played)); }
  input::-webkit-slider-thumb { appearance:none; width:28px; height:28px; margin-top:-9px; border:4px solid var(--panel); border-radius:50%; background:var(--sim); box-shadow:0 0 0 1px var(--sim); }
  input::-moz-range-thumb { box-sizing:border-box; width:28px; height:28px; border:4px solid var(--panel); border-radius:50%; background:var(--sim); box-shadow:0 0 0 1px var(--sim); }
  .keys { display:flex; flex-wrap:wrap; align-items:center; gap:10px; }
  .keys .btn { min-height:60px; min-width:60px; }
  .keys .play { flex:1 1 180px; max-width:340px; background:var(--sim); color:var(--sim-ink); font-size:var(--t-lg); }
  .keys .play .ic { color:var(--sim-ink); }
  .seg { margin-left:auto; }
  .seg button { min-height:52px; min-width:52px; padding:0 10px; }
  .seg button.on { background:var(--sim); color:var(--sim-ink); }
  /* In a small window the speeds stay beside the other keys. */
  @media (max-width: 1150px) {
    .keys .play { flex-basis:120px; }
    .seg button { min-width:44px; padding:0 6px; }
  }
</style>
