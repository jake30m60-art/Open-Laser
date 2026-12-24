<script lang="ts">
  import { t } from '../i18n/index';

  import { onMount, type Snippet } from 'svelte';
  import { ui } from '../stores/ui.svelte';

  // A dialog closes on its button or a completed tap on the backdrop, never
  // on a press that merely lands there; one that owns motion cannot close.
  let { title, wide = false, full = false, dismissable = true, onclose, actions, children }: { title: string; wide?: boolean; full?: boolean; dismissable?: boolean; onclose: () => void; actions?: Snippet; children: Snippet } = $props();
  let pressed = false;
  let backdrop: HTMLDivElement;

  // Escape closes the dialog on top only: not one under another dialog, a
  // question or the keypad, which answer it themselves.
  onMount(() => {
    const escape = (event: KeyboardEvent): void => {
      if (event.key !== 'Escape' || event.defaultPrevented || !dismissable || ui.confirmation || document.querySelector('.osk')) return;
      if ([...document.querySelectorAll('.modal-backdrop')].at(-1) !== backdrop) return;
      event.preventDefault();
      event.stopImmediatePropagation();
      onclose();
    };
    window.addEventListener('keydown', escape, true);
    return () => window.removeEventListener('keydown', escape, true);
  });
</script>

<div class="modal-backdrop" role="presentation" bind:this={backdrop}
  onpointerdown={(e) => { pressed = e.target === e.currentTarget; }}
  onpointerup={(e) => { if (pressed && dismissable && e.target === e.currentTarget) onclose(); pressed = false; }}>
  <div class="modal" class:wide class:full role="dialog">
    <div class="modal-head"><h2>{title}</h2><div class="modal-head-actions">{#if actions}{@render actions()}{/if}<button
      class="btn btn-ghost icon-only" onclick={onclose} disabled={!dismissable} aria-label={t("Close")}><i class="ic ic-x"></i></button></div></div>
    <div class="modal-body">{@render children()}</div>
  </div>
</div>

<style>
  .modal-head { gap: 12px; }
  .modal-head h2 { min-width: 0; }
  .modal-head-actions { display: flex; align-items: center; gap: 8px; flex: none; }
</style>
