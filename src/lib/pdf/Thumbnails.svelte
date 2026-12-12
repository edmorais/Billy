<script lang="ts">
  // Page thumbnails. Only thumbnails that scroll into view are drawn, two at a time, so a long
  // document costs nothing until you look at its pages.
  import { onDestroy, untrack } from "svelte";
  import type { PDFDocumentProxy } from "./pdfjs";

  let {
    doc,
    current,
    rotation,
    width = 120,
    onGo,
  }: {
    doc: PDFDocumentProxy;
    current: number;
    rotation: number;
    /** How wide each thumbnail is, in pixels: wider when the panel is. */
    width?: number;
    onGo: (page: number) => void;
  } = $props();

  let ratio = $state(1.294);
  let list: HTMLElement;
  const drawn = new Set<number>();
  const queue: number[] = [];
  let running = 0;
  let destroyed = false;

  $effect(() => {
    doc.getPage(1).then((page) => {
      const vp = page.getViewport({ scale: 1, rotation: page.rotate + rotation });
      ratio = vp.height / vp.width;
    });
  });

  // Rotating redraws everything, and so does a new width once the panel stops changing size: until
  // then the thumbnails drawn are stretched to fit.
  let drawnWidth = untrack(() => width);
  $effect(() => {
    const w = width;
    if (w === drawnWidth) return;
    const timer = setTimeout(() => {
      drawnWidth = w;
      redraw(false);
    }, 200);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    void rotation;
    untrack(() => redraw(true));
  });

  /** Draws the visible thumbnails again; `clear` blanks them first, when what they show is wrong. */
  function redraw(clear: boolean) {
    drawn.clear();
    if (clear) list?.querySelectorAll("canvas").forEach((c) => c.getContext("2d")?.clearRect(0, 0, c.width, c.height));
    list?.querySelectorAll<HTMLElement>("[data-page]").forEach((el) => {
      if (visible.has(Number(el.dataset.page))) enqueue(Number(el.dataset.page));
    });
  }

  const visible = new Set<number>();

  function enqueue(n: number) {
    if (drawn.has(n) || queue.includes(n)) return;
    queue.push(n);
    pump();
  }

  async function pump() {
    while (running < 2 && queue.length && !destroyed) {
      const n = queue.shift()!;
      if (!visible.has(n) || drawn.has(n)) continue;
      running++;
      draw(n).finally(() => {
        running--;
        pump();
      });
    }
  }

  async function draw(n: number) {
    const canvas = list?.querySelector<HTMLCanvasElement>(`[data-page="${n}"] canvas`);
    if (!canvas) return;
    drawn.add(n);
    const page = await doc.getPage(n);
    const base = page.getViewport({ scale: 1, rotation: page.rotate + rotation });
    const dpr = window.devicePixelRatio || 1;
    const viewport = page.getViewport({ scale: (drawnWidth * dpr) / base.width, rotation: page.rotate + rotation });
    canvas.width = Math.round(viewport.width);
    canvas.height = Math.round(viewport.height);
    await page.render({ canvas, viewport }).promise.catch(() => drawn.delete(n));
  }

  const observer = new IntersectionObserver(
    (entries) => {
      for (const e of entries) {
        const n = Number((e.target as HTMLElement).dataset.page);
        if (e.isIntersecting) {
          visible.add(n);
          enqueue(n);
        } else visible.delete(n);
      }
    },
    { rootMargin: "300px 0px" },
  );

  function observe(node: HTMLElement) {
    observer.observe(node);
    return { destroy: () => observer.unobserve(node) };
  }

  // Keep the current page's thumbnail in view.
  $effect(() => {
    const el = list?.querySelector<HTMLElement>(`[data-page="${current}"]`);
    el?.scrollIntoView({ block: "nearest" });
  });

  onDestroy(() => {
    destroyed = true;
    observer.disconnect();
  });
</script>

<div class="thumbs" bind:this={list}>
  {#each { length: doc.numPages } as _, i (i)}
    <button
      class="thumb"
      class:on={current === i + 1}
      data-page={i + 1}
      use:observe
      aria-label="Page {i + 1}"
      aria-current={current === i + 1 ? "page" : undefined}
      onclick={() => onGo(i + 1)}
    >
      <canvas style:width="{width}px" style:height="{Math.round(width * ratio)}px"></canvas>
      <span class="num">{i + 1}</span>
    </button>
  {/each}
</div>

<style>
  .thumbs {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    padding: 10px 0 16px;
  }

  .thumb {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    padding: 4px;
    border: 0;
    border-radius: var(--radius);
    background: none;
  }

  .thumb canvas {
    display: block;
    background: #ffffff;
    box-shadow: 0 0 0 1px var(--line);
  }

  .thumb:hover canvas {
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 45%, var(--line));
  }

  .thumb.on canvas {
    box-shadow: 0 0 0 2px var(--accent);
  }

  .num {
    color: var(--muted);
    font-size: 11px;
    font-variant-numeric: tabular-nums;
  }

  .thumb.on .num {
    color: var(--fg);
    font-weight: 600;
  }
</style>
