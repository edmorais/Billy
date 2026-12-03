<script lang="ts" module>
  // 16×16 line icons drawn with currentColor.
  const paths = {
    "chevron-right": "M6 4l4 4-4 4",
    "chevron-left": "M10 4l-4 4 4 4",
    "chevron-down": "M4 6l4 4 4-4",
    "chevron-up": "M4 10l4-4 4 4",
    "arrow-up": "M8 13V3M4 7l4-4 4 4",
    "arrow-left": "M13 8H3M7 4L3 8l4 4",
    "arrow-right": "M3 8h10M9 4l4 4-4 4",
    folder: "M2 4.5A1.5 1.5 0 0 1 3.5 3h3l1.5 1.5h4.5A1.5 1.5 0 0 1 14 6v5.5a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 2 11.5z",
    shelf: "M2 13.5h12M3.5 13.5V4M6 13.5V5.5M8.5 13.5V3.5M10.5 13.5l2-8.5 1.5.4-2 8.1",
    plus: "M8 3v10M3 8h10",
    settings:
      "M8 10a2 2 0 1 0 0-4 2 2 0 0 0 0 4zM13 8a5 5 0 0 0-.1-1l1.3-1-1.2-2-1.5.6a5 5 0 0 0-1.7-1L9.5 2h-3l-.3 1.6a5 5 0 0 0-1.7 1L3 4l-1.2 2 1.3 1a5 5 0 0 0 0 2l-1.3 1L3 12l1.5-.6a5 5 0 0 0 1.7 1l.3 1.6h3l.3-1.6a5 5 0 0 0 1.7-1L13 12l1.2-2-1.3-1a5 5 0 0 0 .1-1z",
    search: "M7 12A5 5 0 1 0 7 2a5 5 0 0 0 0 10zM14 14l-3.5-3.5",
    x: "M4 4l8 8M12 4l-8 8",
    "sort-asc": "M5 13V3M2 6l3-3 3 3M10 4h4M10 8h3M10 12h2",
    "sort-desc": "M5 3v10M2 10l3 3 3-3M10 4h2M10 8h3M10 12h4",
    "grid-s": "M2 2h3v3H2zM6.5 2h3v3h-3zM11 2h3v3h-3zM2 6.5h3v3H2zM6.5 6.5h3v3h-3zM11 6.5h3v3h-3zM2 11h3v3H2zM6.5 11h3v3h-3zM11 11h3v3h-3z",
    "grid-m": "M2.5 2.5h4.5v4.5H2.5zM9 2.5h4.5v4.5H9zM2.5 9h4.5v4.5H2.5zM9 9h4.5v4.5H9z",
    "grid-l": "M2.5 2.5h11v11h-11zM2.5 8h11M8 2.5v11",
    details: "M2 3.5h3v3H2zM7 4h7M7 6h5M2 9.5h3v3H2zM7 10h7M7 12h5",
    compact: "M2 3.5h12M2 6.5h12M2 9.5h12M2 12.5h12",
    subfolders: "M2 3h4l1 1h4v3M4 7h4l1 1h5v5H4z",
    group: "M2 3h12M2 7.5h5M2 10.5h5M2 13.5h5M9 7.5h5v6H9z",
    book: "M3 2.5h7.5a2 2 0 0 1 2 2v9H5a2 2 0 0 1-2-2zM3 11.5a2 2 0 0 1 2-2h7.5",
    star: "M8 1.8l1.9 3.9 4.3.6-3.1 3 .7 4.3L8 11.6l-3.8 2 .7-4.3-3.1-3 4.3-.6z",
    check: "M3 8.5l3 3 7-7",
    "check-circle": "M8 14.5a6.5 6.5 0 1 0 0-13 6.5 6.5 0 0 0 0 13zM5 8.2l2 2 4-4",
    external: "M9 2.5h4.5V7M13.5 2.5L7 9M11.5 9.5v3a1 1 0 0 1-1 1h-7a1 1 0 0 1-1-1v-7a1 1 0 0 1 1-1h3",
    "folder-open": "M2 12.5V4a1 1 0 0 1 1-1h3l1.5 1.5H12a1 1 0 0 1 1 1V7M2 12.5L4 7h11l-2 5.5z",
    copy: "M5.5 5.5h7v8h-7zM3.5 10.5v-8h7",
    pen: "M10.5 2.5l3 3-8 8H2.5v-3zM9 4l3 3",
    sync:"M13 6.5A5 5 0 0 0 3.6 5M3 9.5A5 5 0 0 0 12.4 11M3.5 2.5V5H6M12.5 13.5V11H10",
    alert: "M8 2l6.5 11.5h-13zM8 6.5v3.5M8 12v.01",
    clock: "M8 14.5a6.5 6.5 0 1 0 0-13 6.5 6.5 0 0 0 0 13zM8 4.5V8l2.5 1.6",
    palette: "M8 14.5a6.5 6.5 0 1 1 6.5-6.5c0 1.6-1.3 2.5-2.6 2.5H10a1.2 1.2 0 0 0-.8 2 1.2 1.2 0 0 1-1.2 2zM5 7.2v.01M8 4.8v.01M11 7.2v.01",
    info: "M8 14.5a6.5 6.5 0 1 0 0-13 6.5 6.5 0 0 0 0 13zM8 7.2V11M8 5v.01",
    sidebar: "M2.5 3h11v10h-11zM6.5 3v10",
    present: "M2 2.5h12v8.5H2zM8 11v2.5M5 13.5h6M6.5 5l3 1.75-3 1.75z",
    notes: "M3.5 2h9v12h-9zM5.5 5h5M5.5 7.5h5M5.5 10h3",
    minus: "M3 8h10",
    rotate: "M12.8 9.5A5 5 0 1 1 11.5 4.5M12.5 2v3h-3",
    highlighter: "M10 2.5l3.5 3.5-5.5 5.5H4.5V8zM2.5 13.5h7",
    draw: "M2.5 11.5c1.5-3 2.7-6 4.3-6 1.8 0 .7 5.5 2.7 5.5 1.5 0 2.4-2.5 4-4",
    image: "M2.5 3h11v10h-11zM2.5 11l3.5-3.5 3 3 2-2 2.5 2.5M10.5 6v.01",
    "scroll-vertical": "M4 1.5h8v5.5H4zM4 9h8v5.5H4z",
    "scroll-wrapped": "M1.5 2.5h5.5v5H1.5zM9 2.5h5.5v5H9zM1.5 9.5h5.5v4H1.5z",
    "scroll-horizontal": "M1.5 4h5.5v8H1.5zM9 4h5.5v8H9z",
    "scroll-page": "M4 2h8v12H4zM6 5h4M6 7.5h4M6 10h2.5",
    case: "M2 12l2.5-7 2.5 7M2.8 10h3.4M9.5 8.5a2 2 0 1 1 0 3.5M13.5 8v4",
    "whole-word": "M2 5v6h12V5M5 8.5h6",
    pointer: "M4 2.5l8 5.5-3.5.8 2 3.7-1.6.8-2-3.7L4 12z",
    text: "M3.5 4V3h9v1M8 3v10M6 13h4",
    print: "M4.5 6V2.5h7V6M4.5 11.5h-2v-5h11v5h-2M4.5 9.5h7v4h-7z",
    trash: "M3 4.5h10M6.5 4.5V3h3v1.5M4.5 4.5l.7 9h5.6l.7-9M7 7v4.5M9 7v4.5",
    "eye-off":"M2 8s2.2-4.5 6-4.5S14 8 14 8s-2.2 4.5-6 4.5S2 8 2 8zM8 10a2 2 0 1 0 0-4 2 2 0 0 0 0 4zM2.5 2.5l11 11",
  } as const;

  export type IconName = keyof typeof paths;
</script>

<script lang="ts">
  let { name, size = 16, filled = false }: { name: IconName; size?: number; filled?: boolean } = $props();
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 16 16"
  fill={filled ? "currentColor" : "none"}
  stroke="currentColor"
  stroke-width="1.4"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  <path d={paths[name]} />
</svg>
