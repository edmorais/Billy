<script lang="ts" module>
  export interface OutlineNode {
    title: string;
    dest: string | unknown[] | null;
    url: string | null;
    items: OutlineNode[];
  }
</script>

<script lang="ts">
  // The document's outline (its bookmarks), as a tree. Click an entry to go there.
  import Icon from "$lib/components/Icon.svelte";
  import Self from "./Outline.svelte";

  let {
    items,
    onGo,
    depth = 0,
  }: { items: OutlineNode[]; onGo: (item: OutlineNode) => void; depth?: number } = $props();

  // Top-level entries start expanded when there are only a few of them.
  let open: Record<number, boolean> = $state({});
  const isOpen = (i: number) => open[i] ?? (depth === 0 && items.length <= 12);
</script>

<ul role={depth === 0 ? "tree" : "group"}>
  {#each items as item, i (i)}
    <li role="treeitem" aria-selected="false" aria-expanded={item.items.length ? isOpen(i) : undefined}>
      <div class="row" style:padding-left="{depth * 14 + 4}px">
        {#if item.items.length}
          <button class="twisty" aria-label={isOpen(i) ? "Collapse" : "Expand"} onclick={() => (open[i] = !isOpen(i))}>
            <Icon name={isOpen(i) ? "chevron-down" : "chevron-right"} size={12} />
          </button>
        {:else}
          <span class="twisty"></span>
        {/if}
        <button class="title" title={item.title} onclick={() => onGo(item)}>{item.title}</button>
      </div>
      {#if item.items.length && isOpen(i)}
        <Self items={item.items} {onGo} depth={depth + 1} />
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
    border-radius: var(--radius);
  }

  .row:hover {
    background: var(--hover);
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
