<script lang="ts" module>
  export interface PdfAnnotation {
    id: string;
    page: number;
    subtype: string;
    /** [x1, y1, x2, y2] in PDF units. */
    rect: number[];
    text: string;
    /** A comment on the annotation, when it is not the text itself. */
    comment: string;
    author: string;
  }
</script>

<script lang="ts">
  // A PDF's annotations, page by page, including ones not saved yet. Click one to go to it.
  import Icon, { type IconName } from "$lib/components/Icon.svelte";

  let {
    items,
    loading,
    modified,
    onGo,
  }: { items: PdfAnnotation[] | null; loading: boolean; modified: boolean; onGo: (a: PdfAnnotation) => void } = $props();

  const kinds: Record<string, { label: string; icon: IconName }> = {
    Highlight: { label: "Highlight", icon: "highlighter" },
    Underline: { label: "Underline", icon: "highlighter" },
    StrikeOut: { label: "Strikeout", icon: "highlighter" },
    Squiggly: { label: "Squiggle", icon: "highlighter" },
    FreeText: { label: "Text", icon: "text" },
    Text: { label: "Note", icon: "text" },
    Ink: { label: "Drawing", icon: "draw" },
    Stamp: { label: "Image", icon: "image" },
  };
  const kind = (subtype: string) => kinds[subtype] ?? { label: subtype, icon: "pen" as IconName };
</script>

{#if modified}
  <p class="unsaved">Some of these changes are not saved yet. Save (Ctrl+S) to keep them.</p>
{/if}
{#if loading && !items}
  <p class="muted empty">Reading the annotations…</p>
{:else if items && !items.length}
  <p class="muted empty">This PDF has no annotations. Use the highlight, text and drawing tools to add some.</p>
{:else if items}
  <ul>
    {#each items as a (a.id)}
      {@const k = kind(a.subtype)}
      <li>
        <button onclick={() => onGo(a)}>
          <span class="head">
            <Icon name={k.icon} size={13} />
            <span>{k.label}</span>
            <span class="muted page">Page {a.page}</span>
          </span>
          {#if a.text}<span class="text">{a.text}</span>{/if}
          {#if a.comment}<span class="comment">{a.comment}</span>{/if}
          {#if a.author}<span class="muted author">{a.author}</span>{/if}
        </button>
      </li>
    {/each}
  </ul>
{/if}

<style>
  .comment {
    padding-left: 8px;
    border-left: 2px solid var(--accent);
    font-size: 12px;
    line-height: 1.4;
    white-space: pre-wrap;
  }

  ul {
    margin: 0;
    padding: 4px 0;
    list-style: none;
  }

  button {
    display: flex;
    flex-direction: column;
    gap: 3px;
    width: 100%;
    padding: 7px 8px;
    border: 0;
    border-radius: var(--radius);
    background: none;
    text-align: left;
  }

  button:hover {
    background: var(--hover);
  }

  .head {
    display: flex;
    align-items: center;
    gap: 6px;
    font-weight: 600;
  }

  .page {
    margin-left: auto;
    font-weight: 400;
    font-size: 12px;
  }

  .text {
    display: -webkit-box;
    overflow: hidden;
    font-size: 12px;
    line-height: 1.4;
    line-clamp: 4;
    -webkit-line-clamp: 4;
    -webkit-box-orient: vertical;
  }

  .author {
    font-size: 11px;
  }

  .empty,
  .unsaved {
    margin: 0;
    padding: 12px;
    font-size: 12px;
  }

  .unsaved {
    margin: 6px;
    border-radius: var(--radius);
    background: color-mix(in srgb, var(--accent) 14%, transparent);
  }
</style>
