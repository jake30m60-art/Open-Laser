<script lang="ts" module>
  /** One entry of the menu; `line` sets it apart from those above. */
  export type MenuItem = { label: string; icon?: string; danger?: boolean; line?: boolean; disabled?: boolean; run: () => unknown };
</script>

<script lang="ts">
  // A button that opens a short list of actions: the rare ones, kept out of
  // the way of those used every day. A tap beside it or Escape closes it.
  // Switches come as children: the list stays open while they are set.
  import type { Snippet } from 'svelte';

  let { label, icon, text = label, primary = false, up = false, left = false, items = [], children }: {
    label: string;
    icon?: string;
    /** What the button says; empty for the icon alone. */
    text?: string;
    primary?: boolean;
    /** Opens above the button, at the foot of a panel. */
    up?: boolean;
    /** Opens toward the right, from a button at the left edge. */
    left?: boolean;
    items?: MenuItem[];
    children?: Snippet;
  } = $props();
  let open = $state(false);
  let root = $state<HTMLDivElement | null>(null);

  $effect(() => {
    if (!open) return;
    const away = (e: PointerEvent) => { if (root && !root.contains(e.target as Node)) open = false; };
    const escape = (e: KeyboardEvent) => { if (e.key === 'Escape') { open = false; e.preventDefault(); e.stopImmediatePropagation(); } };
    document.addEventListener('pointerdown', away, true);
    window.addEventListener('keydown', escape, true);
    return () => {
      document.removeEventListener('pointerdown', away, true);
      window.removeEventListener('keydown', escape, true);
    };
  });
  function pick(item: MenuItem): void {
    open = false;
    void item.run();
  }
</script>

<div class="menu" bind:this={root}>
  <button class="btn {primary ? 'btn-primary' : 'btn-ghost'}" class:icon-only={!text} aria-haspopup="menu" aria-expanded={open} aria-label={label} title={text ? undefined : label} onclick={() => (open = !open)}>
    {#if icon}<i class="ic {icon}"></i>{/if}{text}{#if text}<i class="ic ic-chev-down"></i>{/if}
  </button>
  {#if open}
    <div class="menu-pop" class:up class:left role="menu">
      {#each items as item (item.label)}
        <button role="menuitem" class:danger={item.danger} class:line={item.line} disabled={item.disabled} onclick={() => pick(item)}>
          <i class="ic {item.icon ?? ''}" class:blank={!item.icon}></i>{item.label}
        </button>
      {/each}
      {@render children?.()}
    </div>
  {/if}
</div>

<style>
  .menu { position: relative; flex: none; }
  .menu > .btn { width: 100%; }
  .menu > .btn.icon-only { width: var(--touch); }
  .menu > .btn .ic-chev-down { width: 16px; height: 16px; }
  .menu-pop { position: absolute; top: calc(100% + 6px); right: 0; z-index: 30; min-width: 250px; padding: 6px; display: flex; flex-direction: column; background: var(--panel); border: 1px solid var(--line); border-radius: 14px; box-shadow: var(--shadow); }
  .menu-pop.up { top: auto; bottom: calc(100% + 6px); }
  .menu-pop.left { right: auto; left: 0; }
  .menu-pop :global(button) { display: flex; align-items: center; gap: 12px; min-height: 48px; padding: 0 14px; border: 0; border-radius: 10px; background: none; color: var(--ink); font: inherit; font-weight: 600; text-align: left; white-space: nowrap; cursor: pointer; }
  .menu-pop :global(button:hover) { background: var(--panel-2); }
  .menu-pop :global(button:disabled) { opacity: .42; cursor: not-allowed; }
  .menu-pop :global(.ic) { width: 20px; height: 20px; color: var(--ink-3); flex: none; }
  .menu-pop :global(.blank) { visibility: hidden; }
  .menu-pop :global(.line) { margin-top: 13px; }
  .menu-pop :global(.line)::before { content: ''; position: absolute; left: 14px; right: 14px; margin-top: -61px; border-top: 1px solid var(--line); }
  .menu-pop .danger, .menu-pop .danger .ic { color: var(--danger); }
</style>
