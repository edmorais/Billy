<script lang="ts">
  // A handle on a side panel's inner edge: drag it to make the panel wider or narrower. The arrow
  // keys move it too, and a double-click puts the panel back to its usual width.
  let {
    width = $bindable(),
    min,
    max,
    initial,
    edge,
    label,
    onDone,
  }: {
    width: number;
    min: number;
    max: number;
    /** The usual width, for a double-click. */
    initial: number;
    /** Which edge of the panel the handle is on: dragging away from the panel widens it. */
    edge: "left" | "right";
    label: string;
    /** When a drag or a key press has finished changing the width. */
    onDone: (width: number) => void;
  } = $props();

  let dragging = $state(false);
  let startX = 0;
  let startWidth = 0;

  /** No wider than leaves the page some room. */
  function limit(node: HTMLElement): number {
    const stage = node.closest(".body")?.querySelector<HTMLElement>(".stage");
    if (!stage) return max;
    return Math.max(min, Math.min(max, node.parentElement!.offsetWidth + stage.offsetWidth - 240));
  }

  const clamp = (v: number, hi: number) => Math.round(Math.max(min, Math.min(hi, v)));

  let ceiling = 0;

  function down(event: PointerEvent) {
    if (event.button !== 0) return;
    event.preventDefault();
    const node = event.currentTarget as HTMLElement;
    node.setPointerCapture(event.pointerId);
    ceiling = limit(node);
    startX = event.clientX;
    startWidth = width;
    dragging = true;
  }

  function move(event: PointerEvent) {
    if (!dragging) return;
    const dx = event.clientX - startX;
    width = clamp(startWidth + (edge === "right" ? dx : -dx), ceiling);
  }

  function up(event: PointerEvent) {
    if (!dragging) return;
    dragging = false;
    (event.currentTarget as HTMLElement).releasePointerCapture(event.pointerId);
    if (width !== startWidth) onDone(width);
  }

  function key(event: KeyboardEvent) {
    const step = event.shiftKey ? 64 : 16;
    const wider = edge === "right" ? "ArrowRight" : "ArrowLeft";
    const narrower = edge === "right" ? "ArrowLeft" : "ArrowRight";
    let next: number;
    if (event.key === wider) next = width + step;
    else if (event.key === narrower) next = width - step;
    else if (event.key === "Home") next = min;
    else if (event.key === "End") next = max;
    else return;
    event.preventDefault();
    event.stopPropagation();
    next = clamp(next, limit(event.currentTarget as HTMLElement));
    if (next !== width) {
      width = next;
      onDone(width);
    }
  }

  function reset() {
    if (width === initial) return;
    width = initial;
    onDone(width);
  }
</script>

<!-- A focusable separator is a control (a "window splitter" in ARIA), which Svelte doesn't know. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
  class="resizer {edge}"
  class:dragging
  role="separator"
  aria-orientation="vertical"
  aria-label={label}
  aria-valuemin={min}
  aria-valuemax={max}
  aria-valuenow={width}
  tabindex="0"
  title="Drag to resize. Double-click for the usual width."
  onpointerdown={down}
  onpointermove={move}
  onpointerup={up}
  onpointercancel={up}
  ondblclick={reset}
  onkeydown={key}
></div>

<style>
  /* A strip a few pixels wide over the panel's border; the accent line shows on hover. */
  .resizer {
    position: absolute;
    top: 0;
    bottom: 0;
    z-index: 5;
    width: 7px;
    cursor: col-resize;
    touch-action: none;
  }

  .resizer.right {
    right: -4px;
  }

  .resizer.left {
    left: -4px;
  }

  .resizer::after {
    content: "";
    position: absolute;
    top: 0;
    bottom: 0;
    left: 2px;
    width: 3px;
    background: var(--accent);
    opacity: 0;
    transition: opacity 0.15s;
  }

  .resizer:hover::after,
  .resizer.dragging::after,
  .resizer:focus-visible::after {
    opacity: 1;
    transition-delay: 0.1s;
  }

  .resizer:focus-visible {
    outline: none;
  }
</style>
