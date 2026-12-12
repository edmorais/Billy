// How the reader shows a document when it opens: zoom, scrolling and spreads. Kept in
// Billy's database. The reader's toolbar can still change them for the open document.

import { api } from "./api";

/** PDF.js zoom values. */
export type ReaderZoom = "auto" | "page-fit" | "page-actual";
/** PDF.js scroll modes: vertical, horizontal, wrapped, page by page. */
export type ReaderScroll = 0 | 1 | 2 | 3;
/** PDF.js spread modes: none, odd, even. */
export type ReaderSpread = 0 | 1 | 2;

export const zoomOptions: { value: ReaderZoom; label: string }[] = [
  { value: "auto", label: "Automatic" },
  { value: "page-fit", label: "Page fit" },
  { value: "page-actual", label: "Actual size" },
];

export const scrollOptions: { value: ReaderScroll; label: string }[] = [
  { value: 0, label: "Vertical" },
  { value: 1, label: "Horizontal" },
  { value: 2, label: "Wrapped" },
  { value: 3, label: "Page by page" },
];

export const spreadOptions: { value: ReaderSpread; label: string }[] = [
  { value: 0, label: "Single pages" },
  { value: 1, label: "Odd spreads" },
  { value: 2, label: "Even spreads" },
];

/** The annotation tools' settings, which the reader's toolbar changes and Billy remembers. */
export interface ToolOptions {
  highlightColor: string;
  /** Thickness of free-hand highlights, drawn with the highlighter away from text. */
  highlightThickness: number;
  textColor: string;
  textSize: number;
  inkColor: string;
  inkThickness: number;
  /** 0.05 to 1. */
  inkOpacity: number;
}

/** The highlighter's colors (PDF.js's own). */
export const highlightColors = [
  { name: "Yellow", value: "#FFFF98" },
  { name: "Green", value: "#53FFBC" },
  { name: "Blue", value: "#80EBFF" },
  { name: "Pink", value: "#FFCBE6" },
  { name: "Red", value: "#FF4F5F" },
];

/** Colors for text and drawings. */
export const penColors = [
  { name: "Black", value: "#000000" },
  { name: "Red", value: "#E5484D" },
  { name: "Blue", value: "#2F6FB3" },
  { name: "Green", value: "#2F9E5B" },
  { name: "Orange", value: "#F2A93B" },
  { name: "White", value: "#FFFFFF" },
];

export const textSizes = [10, 12, 14, 16, 20, 24, 32];

export const defaultTools: ToolOptions = {
  highlightColor: "#FFFF98",
  highlightThickness: 12,
  textColor: "#000000",
  textSize: 14,
  inkColor: "#E5484D",
  inkThickness: 3,
  inkOpacity: 1,
};

/** How wide the reader's side panels can be, in pixels. */
export const SIDEBAR_WIDTH = { min: 160, default: 200, max: 480 };
export const NOTES_WIDTH = { min: 200, default: 260, max: 560 };

export const readerPrefs = $state<{
  zoom: ReaderZoom;
  scroll: ReaderScroll;
  spread: ReaderSpread;
  /** The reader's side panels, opened as they were last. */
  sidebar: boolean;
  section: "pages" | "outline";
  notes: boolean;
  /** The side panels' widths, as you last dragged them. */
  sidebarWidth: number;
  notesWidth: number;
  tools: ToolOptions;
}>({
  zoom: "page-fit",
  scroll: 0,
  spread: 0,
  sidebar: false,
  section: "pages",
  notes: false,
  sidebarWidth: SIDEBAR_WIDTH.default,
  notesWidth: NOTES_WIDTH.default,
  tools: { ...defaultTools },
});

let saving: Promise<unknown> = Promise.resolve();

export function setReaderPrefs(change: Partial<typeof readerPrefs>) {
  Object.assign(readerPrefs, change);
  const value = $state.snapshot(readerPrefs);
  saving = saving.then(() => api.setSetting("reader", value)).catch(() => {});
}

export function setToolOption<K extends keyof ToolOptions>(key: K, value: ToolOptions[K]) {
  setReaderPrefs({ tools: { ...readerPrefs.tools, [key]: value } });
}

const isColor = (v: unknown): v is string => typeof v === "string" && /^#[0-9a-f]{6}$/i.test(v);
const inRange = (v: unknown, min: number, max: number): v is number => typeof v === "number" && v >= min && v <= max;

/** With the settings from Billy's database. Values Billy does not know are ignored. */
export function initReaderPrefs(saved: Record<string, unknown> | undefined) {
  const s = saved ?? {};
  if (zoomOptions.some((o) => o.value === s.zoom)) readerPrefs.zoom = s.zoom as ReaderZoom;
  if (scrollOptions.some((o) => o.value === s.scroll)) readerPrefs.scroll = s.scroll as ReaderScroll;
  if (spreadOptions.some((o) => o.value === s.spread)) readerPrefs.spread = s.spread as ReaderSpread;
  if (typeof s.sidebar === "boolean") readerPrefs.sidebar = s.sidebar;
  if (s.section === "pages" || s.section === "outline") readerPrefs.section = s.section;
  if (typeof s.notes === "boolean") readerPrefs.notes = s.notes;
  if (inRange(s.sidebarWidth, SIDEBAR_WIDTH.min, SIDEBAR_WIDTH.max)) readerPrefs.sidebarWidth = s.sidebarWidth;
  if (inRange(s.notesWidth, NOTES_WIDTH.min, NOTES_WIDTH.max)) readerPrefs.notesWidth = s.notesWidth;
  const t = (s.tools ?? {}) as Record<string, unknown>;
  const tools = { ...defaultTools };
  if (isColor(t.highlightColor)) tools.highlightColor = t.highlightColor;
  if (inRange(t.highlightThickness, 8, 24)) tools.highlightThickness = t.highlightThickness;
  if (isColor(t.textColor)) tools.textColor = t.textColor;
  if (inRange(t.textSize, 5, 100)) tools.textSize = t.textSize;
  if (isColor(t.inkColor)) tools.inkColor = t.inkColor;
  if (inRange(t.inkThickness, 1, 20)) tools.inkThickness = t.inkThickness;
  if (inRange(t.inkOpacity, 0.05, 1)) tools.inkOpacity = t.inkOpacity;
  readerPrefs.tools = tools;
}
