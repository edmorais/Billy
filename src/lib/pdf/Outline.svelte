<script lang="ts" module>
  export interface OutlineNode {
    title: string;
    dest: string | unknown[] | null;
    url: string | null;
    items: OutlineNode[];
    /** The page the entry goes to, once known; for an entry with no destination, its first child's. */
    page?: number | null;
  }

  /**
   * Where you are reading in the outline: the indexes, level by level, of the last entry that starts
   * on or before the page. Empty when the page comes before every entry.
   */
  export function outlinePath(items: OutlineNode[], page: number): number[] {
    let best = -1;
    items.forEach((item, i) => {
      if (item.page != null && item.page <= page && (best < 0 || item.page >= items[best].page!)) best = i;
    });
    return best < 0 ? [] : [best, ...outlinePath(items[best].items, page)];
  }
</script>

<script lang="ts">
  // The document's outline (its bookmarks), as a tree. Click an entry to go there. It follows your
  // reading: the section with the page you're on opens, and its entry is marked and kept in view.
  import { untrack } from "svelte";
  import Icon from "$lib/components/Icon.svelte";
  import Self from "./Outline.svelte";

  let {
    items,
    onGo,
    current = [],
    path = [],
    depth = 0,
  }: {
    items: OutlineNode[];
    onGo: (item: OutlineNode, path: number[]) => void;
    /** The current entry's path from this level down (see outlinePath). */
    current?: number[];
    /** This level's own path from the top. */
    path?: number[];
    depth?: number;
  } = $props();

  // Open and closed by hand (true, false), or opened to follow your reading ("auto"): those go back
  // to how they were when you read past them. Top-level entries start open when there are only a few
  // of them.
  let open: Record<number, boolean | "auto"> = $state({});
  const before: Record<number, boolean | undefined> = {};
  const isOpen = (i: number) => {
    const o = open[i];
    return o === undefined ? depth === 0 && items.length <= 12 : o !== false;
  };

  function toggle(i: number) {
    open[i] = !isOpen(i);
    delete before[i];
  }

  const rows: HTMLElement[] = [];
  let followed = "";

  $effect(() => {
    const key = current.join("/");
    if (key === followed) return;
    followed = key;
    untrack(() => {
      // The section the current entry is inside, at this level.
      const inside = current.length > 1 ? current[0] : -1;
      for (const k of Object.keys(open).map(Number)) {
        if (open[k] !== "auto" || k === inside) continue;
        if (before[k] === undefined) delete open[k];
        else open[k] = before[k];
        delete before[k];
      }
      if (inside >= 0 && !isOpen(inside)) {
        before[inside] = open[inside] as boolean | undefined;
        open[inside] = "auto";
      }
      if (current.length === 1) rows[current[0]]?.scrollIntoView({ block: "nearest" });
    });
  });
</script>

<ul role={depth === 0 ? "tree" : "group"}>
  {#each items as item, i (i)}
    {@const here = current.length === 1 && current[0] === i}
    <li role="treeitem" aria-selected={here} aria-expanded={item.items.length ? isOpen(i) : undefined}>
      <div class="row" class:here bind:this={rows[i]} style:padding-left="{depth * 14 + 4}px">
        {#if item.items.length}
          <button class="twisty" aria-label={isOpen(i) ? "Collapse" : "Expand"} onclick={() => toggle(i)}>
            <Icon name={isOpen(i) ? "chevron-down" : "chevron-right"} size={12} />
          </button>
        {:else}
          <span class="twisty"></span>
        {/if}
        <button class="title" title={item.title} onclick={() => onGo(item, [...path, i])}>{item.title}</button>
      </div>
      {#if item.items.length && isOpen(i)}
        <Self items={item.items} {onGo} current={current[0] === i ? current.slice(1) : []} path={[...path, i]} depth={depth + 1} />
      {/if}
    </li>
  {/each}
</ul>

<style>
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  .row:hover {
    background: var(--hover);
  }

  /* The entry you're reading. */
  .row.here {
    box-shadow: inset 2px 0 var(--accent);
    background: var(--selection);
  }

  .row.here .title {
    font-weight: 600;
  }

  .twisty {
    display: grid;
    place-items: center;
    flex: none;
    width: 18px;
    height: 24px;
    padding: 0;
    border: 0;
    background: none;
    color: var(--muted);
  }

  .title {
    flex: 1;
    min-width: 0;
    padding: 4px 6px 4px 0;
    border: 0;
    background: none;
    text-align: left;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
