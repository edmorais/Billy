<script lang="ts" module>
  /** The tool whose options show: PDF.js's editor types that have options. */
  export type OptionsTool = "HIGHLIGHT" | "FREETEXT" | "INK";
</script>

<script lang="ts">
  // The options of the annotation tool in use, next to the tools: colors, and the text size or
  // the line thickness. With an annotation selected, they show and change that annotation.
  import { highlightColors, penColors, textSizes, type ToolOptions } from "$lib/readerPrefs.svelte";

  let {
    tool,
    values,
    onChange,
  }: {
    tool: OptionsTool;
    values: ToolOptions;
    onChange: <K extends keyof ToolOptions>(key: K, value: ToolOptions[K]) => void;
  } = $props();

  const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();
</script>

{#snippet swatches(colors: { name: string; value: string }[], current: string, key: "highlightColor" | "textColor" | "inkColor")}
  <div class="swatches" role="radiogroup" aria-label="Color">
    {#each colors as color (color.value)}
      <button
        class="swatch"
        class:on={same(color.value, current)}
        role="radio"
        aria-checked={same(color.value, current)}
        aria-label={color.name}
        title={color.name}
        style:--c={color.value}
        onclick={() => onChange(key, color.value)}
      ></button>
    {/each}
  </div>
{/snippet}

<div class="options" role="group" aria-label="Tool options">
  {#if tool === "HIGHLIGHT"}
    {@render swatches(highlightColors, values.highlightColor, "highlightColor")}
    <label class="range" title="Thickness of free-hand highlights, drawn away from text">
      <span>Thickness</span>
      <input
        type="range"
        min="8"
        max="24"
        step="1"
        value={values.highlightThickness}
        oninput={(e) => onChange("highlightThickness", Number(e.currentTarget.value))}
      />
    </label>
  {:else if tool === "FREETEXT"}
    {@render swatches(penColors, values.textColor, "textColor")}
    <select
      class="field size"
      aria-label="Text size"
      title="Text size"
      value={values.textSize}
      onchange={(e) => onChange("textSize", Number(e.currentTarget.value))}
    >
      {#each textSizes as size (size)}<option value={size}>{size} pt</option>{/each}
      {#if !textSizes.includes(values.textSize)}<option value={values.textSize}>{values.textSize} pt</option>{/if}
    </select>
  {:else}
    {@render swatches(penColors, values.inkColor, "inkColor")}
    <label class="range" title="Line thickness">
      <span>Thickness</span>
      <input
        type="range"
        min="1"
        max="20"
        step="1"
        value={values.inkThickness}
        oninput={(e) => onChange("inkThickness", Number(e.currentTarget.value))}
      />
    </label>
    <label class="range" title="Opacity">
      <span>Opacity</span>
      <input
        type="range"
        min="0.05"
        max="1"
        step="0.05"
        value={values.inkOpacity}
        oninput={(e) => onChange("inkOpacity", Number(e.currentTarget.value))}
      />
    </label>
  {/if}
</div>

<style>
  .options {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 6px;
  }

  .swatches {
    display: flex;
    gap: 3px;
  }

  .swatch {
    width: 18px;
    height: 18px;
    padding: 0;
    border: 1px solid color-mix(in srgb, var(--fg) 30%, transparent);
    border-radius: 50%;
    background: var(--c);
  }

  .swatch:hover {
    border-color: var(--fg);
  }

  .swatch.on {
    box-shadow: 0 0 0 2px var(--panel), 0 0 0 4px var(--accent);
  }

  .range {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--muted);
    font-size: 12px;
    white-space: nowrap;
  }

  .range input {
    width: 72px;
    accent-color: var(--accent);
  }

  .size {
    width: 72px;
    height: 26px;
    padding: 0 4px;
  }
</style>
