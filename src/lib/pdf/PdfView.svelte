<script lang="ts" module>
  /** Where the reader stands: a reopened document goes back there. */
  export interface ViewPlace {
    page: number;
    /** A zoom preset ("page-fit") or a scale (1.25). */
    scale: string | number;
    top: number;
    left: number;
    rotation: number;
    scrollMode: number;
    spreadMode: number;
  }
</script>

<script lang="ts">
  // One PDF, read with PDF.js's PDFViewer component and Billy's own toolbar, sidebar, notes
  // panel and find bar (the same reader as Expedite's). PDF.js draws only the pages in view;
  // the file loads by range (see pdfjs.ts).
  import { onDestroy, onMount, tick, untrack } from "svelte";
  import Icon, { type IconName } from "$lib/components/Icon.svelte";
  import { loadPdfjs, openPdf, type PDFDocumentLoadingTask, type PDFDocumentProxy, type Pdfjs, type PdfSource } from "./pdfjs";
  import Outline, { outlinePath, type OutlineNode } from "./Outline.svelte";
  import Thumbnails from "./Thumbnails.svelte";
  import PanelResizer from "./PanelResizer.svelte";
  import AnnotationList, { type PdfAnnotation } from "./AnnotationList.svelte";
  import ToolOptions, { type OptionsTool } from "./ToolOptions.svelte";
  import { printPdf } from "./print";
  import { LASER_CURSOR } from "$lib/laser";
  import { CommentManager, type CommentRequest } from "./comments";
  import {
    highlightColors,
    NOTES_WIDTH,
    readerPrefs,
    setReaderPrefs,
    setToolOption,
    SIDEBAR_WIDTH,
    type ToolOptions as Tools,
  } from "$lib/readerPrefs.svelte";

  let {
    source,
    name,
    startPage = null,
    startPlace = null,
    active = true,
    presenting = false,
    onPage,
    onModified,
    onError,
    onTogglePresent,
  }: {
    /** The document's bytes. */
    source: PdfSource;
    /** The file's name, for messages. */
    name: string;
    /** The page to open at; otherwise the first. */
    startPage?: number | null;
    /** Where to open, exactly, such as after a save; it overrides `startPage` and the defaults. */
    startPlace?: ViewPlace | null;
    /** Keyboard shortcuts go to the view (false while one of the reader's questions shows). */
    active?: boolean;
    /** Shown full screen: page by page, the whole page, on black. */
    presenting?: boolean;
    /** Called when the page in view changes. */
    onPage?: (page: number) => void;
    /** Called when the annotations change, with whether there are unsaved changes. */
    onModified?: (modified: boolean) => void;
    onError: (message: string) => void;
    /** Ctrl+L, the Present button, and Escape while presenting. */
    onTogglePresent?: () => void;
  } = $props();

  type Viewer = InstanceType<Pdfjs["viewer"]["PDFViewer"]>;
  type EventBus = InstanceType<Pdfjs["viewer"]["EventBus"]>;
  type LinkService = InstanceType<Pdfjs["viewer"]["PDFLinkService"]>;

  let container: HTMLDivElement;
  let pageInput: HTMLInputElement | undefined = $state();
  let findInput: HTMLInputElement | undefined = $state();

  let pdfjs: Pdfjs | null = $state.raw(null);
  let viewer: Viewer | null = null;
  let bus: EventBus | null = null;
  let links: LinkService | null = null;
  let task: PDFDocumentLoadingTask | null = null;
  let doc: PDFDocumentProxy | null = $state.raw(null);
  let destroyed = false;

  let loading = $state(true);
  let failed = $state("");
  let pageCount = $state(0);
  let page = $state(1);
  let pageText = $state("1");
  let scale = $state(1);
  let scalePreset = $state("auto");
  let rotation = $state(0);
  let scrollMode = $state(0);
  let spreadMode = $state(0);
  let editorMode = $state(0);

  // The side panels open as they were last, in any document.
  let sidebarOpen = $state(untrack(() => readerPrefs.sidebar));
  let sidebarTab: "pages" | "outline" = $state(untrack(() => readerPrefs.section));
  let notesOpen = $state(untrack(() => readerPrefs.notes));
  // Their widths, as you last dragged them; saved when a drag ends.
  let sidebarWidth = $state(untrack(() => readerPrefs.sidebarWidth));
  let notesWidth = $state(untrack(() => readerPrefs.notesWidth));
  $effect(() => {
    const now = { sidebar: sidebarOpen, section: sidebarTab, notes: notesOpen };
    untrack(() => {
      if (now.sidebar !== readerPrefs.sidebar || now.section !== readerPrefs.section || now.notes !== readerPrefs.notes) {
        setReaderPrefs(now);
      }
    });
  });
  let outline: OutlineNode[] = $state.raw([]);
  // The outline follows your reading. An entry you click stays the current one while you're on its
  // page, even when another entry starts on the same page.
  let picked = $state.raw<{ path: number[]; page: number } | null>(null);
  let outlineCurrent = $derived(picked && picked.page === page ? picked.path : outlinePath(outline, page));

  let findOpen = $state(false);
  let query = $state("");
  let caseSensitive = $state(false);
  let entireWord = $state(false);
  let findStatus = $state("");
  let matches = $state({ current: 0, total: 0 });

  let passwordPrompt: { retry: boolean; submit: (pw: string) => void } | null = $state(null);
  let password = $state("");

  let menu: "layout" | null = $state(null);

  let modified = $state(false);
  let annotations: PdfAnnotation[] | null = $state(null);
  let annotationsLoading = $state(false);

  const zoomPresets = [
    { value: "auto", label: "Automatic" },
    { value: "page-fit", label: "Page fit" },
    { value: "page-width", label: "Page width" },
    { value: "page-actual", label: "Actual size" },
  ];
  const zoomSteps = [0.5, 0.75, 1, 1.25, 1.5, 2, 3, 4];

  onMount(async () => {
    try {
      pdfjs = await loadPdfjs();
      const { EventBus, PDFLinkService, PDFFindController, PDFViewer } = pdfjs.viewer;
      bus = new EventBus();
      links = new PDFLinkService({ eventBus: bus });
      const findController = new PDFFindController({ eventBus: bus, linkService: links });
      comments = new CommentManager(pdfjs.lib, (request) => openCommentBox(request));
      comments.dialogElement = commentBoxEl ?? null;
      viewer = new PDFViewer({
        container,
        eventBus: bus,
        linkService: links,
        findController,
        // Turns on PDF.js's annotation editor; tools are chosen with `annotationEditorMode`.
        annotationEditorMode: pdfjs.lib.AnnotationEditorType.NONE,
        annotationEditorHighlightColors: highlightColors.map((c) => `${c.name.toLowerCase()}=${c.value}`).join(","),
        imageResourcesPath: "/pdfjs/images/",
        // Comments on annotations (see comments.ts). PDF.js takes this option; its types omit it.
        ...({ commentManager: comments } as object),
        removePageBorders: false,
        // A "Highlight" button over selected text. PDF.js reads it, though its types leave it out.
        ...({ enableHighlightFloatingButton: true } as object),
      });
      links.setViewer(viewer);
      listen();

      task = await openPdf(source, (err) => onError(`Billy could not read ${name}: ${err}`));
      task.onPassword = (submit: (pw: string) => void, reason: number) => {
        password = "";
        passwordPrompt = { retry: reason === pdfjs!.lib.PasswordResponses.INCORRECT_PASSWORD, submit };
      };
      const opened = await task.promise;
      if (destroyed) return;
      doc = opened;
      passwordPrompt = null;
      pageCount = opened.numPages;
      viewer.setDocument(opened);
      links.setDocument(opened);
      const storage = opened.annotationStorage as unknown as { onSetModified: () => void; onResetModified: () => void };
      storage.onSetModified = () => {
        modified = true;
        onModified?.(true);
      };
      storage.onResetModified = () => {
        modified = false;
        onModified?.(false);
      };
      opened.getOutline().then(async (items) => {
        const tree = (items ?? []) as OutlineNode[];
        if (destroyed || !tree.length) return;
        outline = tree;
        const placed = await placeOutline(opened, tree);
        if (!destroyed) outline = placed;
      });
    } catch (err) {
      if (destroyed) return;
      loading = false;
      failed = describe(err);
      onError(`${name}: ${failed}`);
    }
  });

  let place: ViewPlace | null = null;

  /** Where the reader stands, to reopen there. */
  export function currentPlace(): ViewPlace | null {
    return place;
  }

  // Saving is the reader's: it asks for the bytes, and marks them saved.

  /** The PDF with its annotations, as bytes to save. */
  export async function saveBytes(): Promise<Uint8Array | null> {
    return doc ? doc.saveDocument() : null;
  }

  /** After a save: the annotations are no longer unsaved. */
  export function markSaved() {
    doc?.annotationStorage.resetModified();
  }

  // Printing: pages are drawn at print resolution first, which takes a moment for long PDFs.

  let printing: { done: number; total: number; cancelled: boolean } | null = $state(null);

  export async function print() {
    if (!doc || !pdfjs || printing) return;
    printing = { done: 0, total: doc.numPages, cancelled: false };
    try {
      await printPdf(
        doc,
        pdfjs.lib.AnnotationMode.ENABLE_STORAGE,
        ({ done }) => {
          if (printing) printing.done = done;
        },
        () => !!printing?.cancelled,
      );
    } catch (err) {
      onError(`Could not print ${name}: ${err}`);
    } finally {
      printing = null;
    }
  }

  // The annotations in the file, for the notes panel. Read when the panel is first shown.

  const LISTED = new Set([
    "Highlight", "Underline", "StrikeOut", "Squiggly", "Text", "FreeText", "Ink", "Stamp",
    "Square", "Circle", "Line", "Polygon", "PolyLine", "Caret", "FileAttachment",
  ]);

  async function loadAnnotations() {
    const pdf = doc;
    if (!pdf || annotationsLoading) return;
    annotationsLoading = true;
    const found: PdfAnnotation[] = [];
    try {
      for (let n = 1; n <= pdf.numPages; n++) {
        const pageProxy = await pdf.getPage(n);
        const list = (await pageProxy.getAnnotations({ intent: "display" })) as {
          id: string;
          subtype: string;
          rect: number[];
          contentsObj?: { str?: string };
          textContent?: string[];
          overlaidText?: string;
          titleObj?: { str?: string };
        }[];
        for (const a of list) {
          if (!LISTED.has(a.subtype)) continue;
          const quoted = (a.textContent?.join(" ") || a.overlaidText || "").trim();
          const contents = (a.contentsObj?.str ?? "").trim();
          // A highlight's own text is what it marks; its contents, when different, are a comment.
          const comment = quoted && contents !== quoted ? contents : "";
          const text = quoted || contents;
          found.push({ id: a.id, page: n, subtype: a.subtype, rect: a.rect, text, comment, author: a.titleObj?.str ?? "" });
        }
        if (doc !== pdf) return;
      }
      annotations = found;
    } finally {
      annotationsLoading = false;
    }
  }

  $effect(() => {
    if (notesOpen && annotations === null && doc) loadAnnotations();
  });

  // Annotations added, changed or deleted since the file was opened live in PDF.js's annotation
  // storage until the document is opened again, even after Billy saves them. The notes list
  // shows them with the file's own: added ones join it, changed ones replace theirs, and
  // deleted ones leave it. A file's annotation whose comment alone changed keeps its place,
  // with the new comment.

  let live: { added: PdfAnnotation[]; changed: Set<string>; deleted: Set<string>; commented: Map<string, string> } = $state({
    added: [],
    changed: new Set(),
    deleted: new Set(),
    commented: new Map(),
  });

  /** The words found under each new highlight, by its storage key. */
  const highlightText = new Map<string, string>();

  /** The text of the page's text layer under an element, cut to the part it covers. */
  function textUnder(el: HTMLElement): string {
    const box = el.getBoundingClientRect();
    const layer = el.closest(".page")?.querySelector(".textLayer");
    if (!layer || !box.width) return "";
    const parts: string[] = [];
    for (const span of layer.querySelectorAll<HTMLElement>("span")) {
      if (span.querySelector("span")) continue;
      const text = span.textContent ?? "";
      const r = span.getBoundingClientRect();
      if (!text || !r.width) continue;
      const covered = Math.min(box.bottom, r.bottom) - Math.max(box.top, r.top);
      if (covered < r.height / 2) continue;
      const from = Math.max(box.left, r.left);
      const to = Math.min(box.right, r.right);
      if (to <= from) continue;
      // Characters are taken as evenly spread across the span.
      const start = Math.max(0, Math.floor(((from - r.left) / r.width) * text.length));
      const end = Math.min(text.length, Math.ceil(((to - r.left) / r.width) * text.length));
      parts.push(text.slice(start, end));
    }
    return parts.join(" ").replace(/\s+/g, " ").trim();
  }

  function readLive() {
    const storage = doc?.annotationStorage as unknown as
      | { serializable: { map?: Map<string, Record<string, unknown>> }; getRawValue(key: string): unknown }
      | undefined;
    if (!storage || !pdfjs) return;
    const T = pdfjs.lib.AnnotationEditorType;
    const subtypes: Record<number, string> = { [T.FREETEXT]: "FreeText", [T.HIGHLIGHT]: "Highlight", [T.STAMP]: "Stamp", [T.INK]: "Ink" };
    const added: PdfAnnotation[] = [];
    const changed = new Set<string>();
    const deleted = new Set<string>();
    const commented = new Map<string, string>();
    for (const [key, s] of storage.serializable.map ?? []) {
      const id = typeof s.id === "string" ? s.id : null;
      if (s.deleted) {
        if (id) deleted.add(id);
        continue;
      }
      // PDF.js keeps a comment on an annotation as its pop-up's contents.
      const popup = s.popup as { contents?: unknown; deleted?: boolean } | undefined;
      const comment = popup?.deleted ? "" : typeof popup?.contents === "string" ? popup.contents.trim() : "";
      if (id && popup && !Array.isArray(s.rect)) {
        // Only the comment of an annotation in the file changed (from its pop-up).
        commented.set(id, comment);
        continue;
      }
      const subtype = subtypes[s.annotationType as number];
      if (!subtype || !Array.isArray(s.rect)) continue;
      if (id) changed.add(id);
      // A highlight's text is not in its saved form, but it labels the highlight on the page.
      let text = typeof s.value === "string" ? s.value : "";
      if (subtype === "Highlight") {
        // A highlight's words are not kept with it, so they are read off the page under it,
        // once, while its page is drawn.
        if (!highlightText.has(key)) {
          const div = (storage.getRawValue(key) as { div?: HTMLElement } | undefined)?.div;
          const found = div ? textUnder(div) : "";
          if (found) highlightText.set(key, found);
        }
        text = highlightText.get(key) ?? "";
      }
      added.push({ id: `live:${key}`, page: (s.pageIndex as number) + 1, subtype, rect: s.rect as number[], text: text.trim(), comment, author: "" });
    }
    const same =
      JSON.stringify(added) === JSON.stringify(live.added) &&
      [...changed].join() === [...live.changed].join() &&
      [...deleted].join() === [...live.deleted].join() &&
      JSON.stringify([...commented]) === JSON.stringify([...live.commented]);
    if (!same) live = { added, changed, deleted, commented };
  }

  // While the notes show, they follow the changes.
  $effect(() => {
    if (!notesOpen || !doc) return;
    readLive();
    const timer = setInterval(readLive, 700);
    return () => clearInterval(timer);
  });

  /** The notes: the file's annotations as they now stand, in page order, top to bottom. */
  let listed = $derived.by((): PdfAnnotation[] | null => {
    if (annotations === null && !live.added.length) return null;
    const kept = (annotations ?? [])
      .filter((a) => !live.deleted.has(a.id) && !live.changed.has(a.id))
      .map((a) => (live.commented.has(a.id) ? { ...a, comment: live.commented.get(a.id)! } : a));
    return [...kept, ...live.added].sort((a, b) => a.page - b.page || b.rect[3] - a.rect[3]);
  });

  function goToAnnotation(a: PdfAnnotation) {
    viewer?.scrollPageIntoView({ pageNumber: a.page, destArray: [null, { name: "XYZ" }, a.rect[0] - 20, a.rect[3] + 20, null] });
  }

  function describe(err: unknown): string {
    const kind = (err as { name?: string })?.name;
    if (kind === "InvalidPDFException") return "This file is damaged or is not a PDF.";
    if (kind === "PasswordException") return "This PDF needs a password.";
    return String((err as Error)?.message ?? err);
  }

  function listen() {
    if (!bus || !viewer) return;
    bus.on("pagesinit", () => {
      const v = viewer!;
      if (startPlace) {
        // Back where the reader was.
        v.scrollMode = startPlace.scrollMode;
        v.spreadMode = startPlace.spreadMode;
        if (startPlace.rotation) v.pagesRotation = startPlace.rotation;
        v.currentScaleValue = String(startPlace.scale);
        const pageNumber = Math.min(Math.max(1, startPlace.page), v.pagesCount);
        v.scrollPageIntoView({ pageNumber, destArray: [null, { name: "XYZ" }, startPlace.left, startPlace.top, null] });
      } else {
        // How documents open, from Settings > Reader, at the page last read.
        v.scrollMode = readerPrefs.scroll;
        v.spreadMode = readerPrefs.spread;
        v.currentScaleValue = readerPrefs.zoom;
        if (startPage && startPage > 1) v.currentPageNumber = Math.min(startPage, v.pagesCount);
      }
      loading = false;
    });
    bus.on(
      "updateviewarea",
      ({ location }: { location?: { pageNumber: number; scale: string | number; top: number; left: number; rotation: number } }) => {
        if (!location || loading) return;
        place = {
          page: location.pageNumber,
          scale: scalePreset && scalePreset !== "custom" && isNaN(Number(scalePreset)) ? scalePreset : location.scale,
          top: Math.round(location.top),
          left: Math.round(location.left),
          rotation: location.rotation,
          scrollMode: viewer!.scrollMode,
          spreadMode: viewer!.spreadMode,
        };
      },
    );
    bus.on("pagechanging", ({ pageNumber }: { pageNumber: number }) => {
      page = pageNumber;
      if (document.activeElement !== pageInput) pageText = String(pageNumber);
      if (!loading) onPage?.(pageNumber);
    });
    bus.on("scalechanging", ({ scale: s, presetValue }: { scale: number; presetValue?: string }) => {
      scale = s;
      scalePreset = presetValue ?? "";
    });
    bus.on("rotationchanging", ({ pagesRotation }: { pagesRotation: number }) => (rotation = pagesRotation));
    bus.on("scrollmodechanged", ({ mode }: { mode: number }) => (scrollMode = mode));
    bus.on("spreadmodechanged", ({ mode }: { mode: number }) => (spreadMode = mode));
    // PDF.js takes tool settings only once its editor is ready, which is when a tool is first
    // chosen; they are sent then, each time, so new annotations use the remembered ones.
    bus.on("annotationeditormodechanged", ({ mode }: { mode: number }) => {
      editorMode = mode;
      if (mode > 0 && !hasSelection) applyToolDefaults();
    });
    bus.on("editingstateschanged", ({ details }: { details: { hasSelectedEditor?: boolean } }) => {
      if (details.hasSelectedEditor !== undefined) {
        const was = hasSelection;
        hasSelection = details.hasSelectedEditor;
        if (!hasSelection) {
          reported = {};
          reportedTool = null;
          // Options picked while an annotation was selected went only to it in PDF.js; the
          // next annotations take them now.
          if (was && editorMode > 0) applyToolDefaults();
        }
      }
    });
    bus.on("annotationeditoruimanager", ({ uiManager }: { uiManager: EditorManager }) => (editorManager = uiManager));
    // PDF.js asks the app to switch tools when it makes an annotation itself (the Highlight and
    // Comment buttons over selected text, with the Select tool on); it adds the highlight, and
    // opens the comment box, once the tool has changed.
    bus.on("showannotationeditorui", ({ mode }: { mode: number }) => {
      if (viewer) viewer.annotationEditorMode = { mode };
    });
    bus.on("annotationeditorparamschanged", ({ details }: { details: [number, unknown][] }) => onParamsReported(details));
    bus.on("updatefindmatchescount", ({ matchesCount }: { matchesCount: { current: number; total: number } }) => {
      matches = matchesCount;
    });
    bus.on(
      "updatefindcontrolstate",
      ({ state, previous, matchesCount }: { state: number; previous?: boolean; matchesCount: { current: number; total: number } }) => {
        const S = pdfjs!.viewer.FindState;
        matches = matchesCount;
        findStatus =
          state === S.NOT_FOUND ? "Not found"
          : state === S.WRAPPED ? (previous ? "Continued from the end" : "Continued from the start")
          : state === S.PENDING ? "Searching…"
          : "";
      },
    );
  }

  // Presenting shows one whole page at a time on black; stopping puts the reader's layout back.
  let beforePresenting: { scrollMode: number; spreadMode: number; scale: string } | null = null;
  $effect(() => {
    const on = presenting;
    if (!viewer || !pageCount) return;
    if (on && !beforePresenting) {
      beforePresenting = {
        scrollMode: viewer.scrollMode,
        spreadMode: viewer.spreadMode,
        scale: scalePreset && scalePreset !== "custom" ? scalePreset : String(scale),
      };
      const at = page;
      viewer.scrollMode = 3;
      viewer.spreadMode = 0;
      viewer.currentScaleValue = "page-fit";
      viewer.currentPageNumber = at;
      container.focus();
    } else if (!on && beforePresenting) {
      const back = beforePresenting;
      beforePresenting = null;
      const at = page;
      viewer.scrollMode = back.scrollMode;
      viewer.spreadMode = back.spreadMode;
      viewer.currentScaleValue = back.scale;
      viewer.currentPageNumber = at;
    }
  });

  // While presenting with a tool on, the pointer hides when it rests.
  let pointerIdle = $state(false);
  let idleTimer: ReturnType<typeof setTimeout> | undefined;
  function wakePointer() {
    pointerIdle = false;
    clearTimeout(idleTimer);
    if (presenting) idleTimer = setTimeout(() => (pointerIdle = true), 2000);
  }

  /** While presenting, a click turns the page: forward, or back on the left third. */
  function presentClick(event: MouseEvent) {
    if (!presenting || !viewer || editorMode > 0) return;
    if ((event.target as HTMLElement).closest("a, .annotationLayer section, input, textarea, button")) return;
    const r = container.getBoundingClientRect();
    if (event.clientX - r.left < r.width / 3) viewer.previousPage();
    else viewer.nextPage();
  }

  // When the view changes size (a panel opens, the window resizes), fitted zooms fit again.
  $effect(() => {
    if (!container) return;
    let frame = 0;
    const observer = new ResizeObserver(() => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        if (!container.clientWidth) return;
        if (viewer && pageCount && ["auto", "page-fit", "page-width"].includes(scalePreset)) {
          viewer.currentScaleValue = scalePreset;
        }
      });
    });
    observer.observe(container);
    return () => {
      cancelAnimationFrame(frame);
      observer.disconnect();
    };
  });

  onDestroy(() => {
    comments?.destroy();
    destroyed = true;
    clearTimeout(idleTimer);
    if (viewer) viewer.setDocument(null as unknown as PDFDocumentProxy);
    task?.destroy();
  });

  // Navigation

  function goTo(n: number) {
    if (!viewer || !pageCount) return;
    viewer.currentPageNumber = Math.min(pageCount, Math.max(1, Math.round(n)));
  }

  function submitPage() {
    const n = Number(pageText);
    if (Number.isFinite(n)) goTo(n);
    pageText = String(page);
    pageInput?.blur();
  }

  function goToOutline(item: OutlineNode, path: number[]) {
    picked = item.page ? { path, page: item.page } : null;
    if (item.dest) links?.goToDestination(item.dest as string);
  }

  /** The outline with the page each entry goes to, so it can follow your reading. */
  async function placeOutline(pdf: PDFDocumentProxy, items: OutlineNode[]): Promise<OutlineNode[]> {
    return Promise.all(
      items.map(async (item) => {
        const children = await placeOutline(pdf, item.items);
        const own = await destinationPage(pdf, item.dest);
        return { ...item, items: children, page: own ?? children.find((c) => c.page != null)?.page ?? null };
      }),
    );
  }

  async function destinationPage(pdf: PDFDocumentProxy, dest: OutlineNode["dest"]): Promise<number | null> {
    try {
      const explicit = typeof dest === "string" ? await pdf.getDestination(dest) : dest;
      const target = Array.isArray(explicit) ? explicit[0] : null;
      if (Number.isInteger(target)) return (target as number) + 1;
      if (target && typeof target === "object") return (await pdf.getPageIndex(target as { num: number; gen: number })) + 1;
    } catch {
      // A broken destination: the entry just doesn't follow along.
    }
    return null;
  }

  // Zoom

  function setZoom(value: string) {
    if (!viewer) return;
    viewer.currentScaleValue = value;
  }

  function zoomBy(steps: number, origin?: [number, number]) {
    viewer?.updateScale({ steps, origin, drawingDelay: 300 });
  }

  function onwheel(event: WheelEvent) {
    if (!event.ctrlKey || !viewer) return;
    event.preventDefault();
    // Mouse wheels move in steps of about 100; touchpad pinches in small fractions.
    viewer.updateScale({ scaleFactor: Math.exp(-event.deltaY / 300), origin: [event.clientX, event.clientY], drawingDelay: 300 });
  }

  let zoomLabel = $derived(`${Math.round(scale * 100)}%`);

  // Layout

  function setScroll(mode: number) {
    if (viewer) viewer.scrollMode = mode;
    menu = null;
  }

  function setSpread(mode: number) {
    if (viewer) viewer.spreadMode = mode;
    menu = null;
  }

  function rotate() {
    if (viewer) viewer.pagesRotation = (viewer.pagesRotation + 90) % 360;
  }

  // Find

  export async function openFind() {
    findOpen = true;
    await tick();
    findInput?.focus();
    findInput?.select();
  }

  function closeFind() {
    findOpen = false;
    bus?.dispatch("findbarclose", { source: null });
    container?.focus();
  }

  function find(again: boolean, previous = false) {
    if (!query) {
      matches = { current: 0, total: 0 };
      findStatus = "";
    }
    bus?.dispatch("find", {
      source: null,
      type: again ? "again" : "",
      query,
      caseSensitive,
      entireWord,
      highlightAll: true,
      findPrevious: previous,
      matchDiacritics: false,
    });
  }

  // Annotation tools (PDF.js's editor), and their options.

  const tools: { id: keyof Pdfjs["lib"]["AnnotationEditorType"]; label: string; icon: IconName }[] = [
    { id: "NONE", label: "Select", icon: "pointer" },
    { id: "HIGHLIGHT", label: "Highlight", icon: "highlighter" },
    { id: "FREETEXT", label: "Text", icon: "text" },
    { id: "INK", label: "Draw", icon: "draw" },
  ];

  function setTool(id: keyof Pdfjs["lib"]["AnnotationEditorType"]) {
    if (!viewer || !pdfjs) return;
    const mode = pdfjs.lib.AnnotationEditorType[id];
    viewer.annotationEditorMode = { mode: editorMode === mode && id !== "NONE" ? pdfjs.lib.AnnotationEditorType.NONE : mode };
  }

  /** Each option, as PDF.js's editor parameter. */
  const PARAMS: Record<keyof Tools, keyof Pdfjs["lib"]["AnnotationEditorParamsType"]> = {
    highlightColor: "HIGHLIGHT_COLOR",
    highlightThickness: "HIGHLIGHT_THICKNESS",
    textColor: "FREETEXT_COLOR",
    textSize: "FREETEXT_SIZE",
    inkColor: "INK_COLOR",
    inkThickness: "INK_THICKNESS",
    inkOpacity: "INK_OPACITY",
  };

  /** An annotation is selected; the options then show and change it. */
  let hasSelection = $state(false);
  /** The selected annotation's options, as PDF.js reports them. */
  let reported: Partial<Tools> = $state({});
  let reportedTool: OptionsTool | null = $state(null);

  function sendParam(key: keyof Tools, value: unknown) {
    if (!pdfjs) return;
    bus?.dispatch("switchannotationeditorparams", { source: null, type: pdfjs.lib.AnnotationEditorParamsType[PARAMS[key]], value });
  }

  /** New annotations start with the remembered options. */
  function applyToolDefaults() {
    for (const key of Object.keys(PARAMS) as (keyof Tools)[]) sendParam(key, readerPrefs.tools[key]);
  }

  function onParamsReported(details: [number, unknown][]) {
    if (!pdfjs || !hasSelection) return;
    const byType = new Map(Object.entries(PARAMS).map(([key, param]) => [pdfjs!.lib.AnnotationEditorParamsType[param], key as keyof Tools]));
    const next: Partial<Tools> = { ...reported };
    for (const [type, value] of details) {
      const key = byType.get(type);
      if (!key) continue;
      (next as Record<string, unknown>)[key] = value;
      reportedTool = key.startsWith("highlight") ? "HIGHLIGHT" : key.startsWith("text") ? "FREETEXT" : "INK";
    }
    reported = next;
  }

  /** PDF.js's editor manager, for ending a drawing before its options change. */
  interface EditorManager {
    readonly hasSelection: boolean;
    endCurrentEditing(): void;
    unselectAll(): void;
  }
  let editorManager: EditorManager | null = null;

  // The box to write a comment on an annotation in, opened from its pop-up (see comments.ts).
  let comments: CommentManager | null = null;
  let commentBox: (CommentRequest & { value: string; left: number; top: number }) | null = $state(null);
  let commentBoxEl: HTMLDivElement | undefined = $state();
  let commentInput: HTMLTextAreaElement | undefined = $state();

  async function openCommentBox(request: CommentRequest | null) {
    if (!request) {
      commentBox = null;
      return;
    }
    // By the annotation, kept inside the window.
    const width = 320;
    const height = Math.max(170, (request.height ?? 0) + 110);
    const left = Math.max(8, Math.min(request.x, window.innerWidth - width - 8));
    const top = Math.max(8, Math.min(request.y, window.innerHeight - height - 8));
    commentBox = { ...request, value: request.text, left, top };
    await tick();
    commentInput?.focus();
  }

  function commentKeys(event: KeyboardEvent) {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      comments?.cancel();
    } else if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      if (commentBox && commentBox.value !== commentBox.text) comments?.save(commentBox.value);
    }
  }

  function changeOption<K extends keyof Tools>(key: K, value: Tools[K]) {
    // PDF.js keeps a drawing open while the Draw tool is on, and recolors all of it with a new
    // color; ending it first keeps the strokes made so far as they are. PDF.js selects the
    // ended drawing, which would take the color instead, so it is unselected.
    if (!hasSelection && editorManager) {
      editorManager.endCurrentEditing();
      if (editorManager.hasSelection) editorManager.unselectAll();
    }
    sendParam(key, value);
    // A selected annotation takes the option too; the next ones always do.
    if (hasSelection) reported = { ...reported, [key]: value };
    setToolOption(key, value);
    // As in Expedite, a highlight or drawing color is picked once: the selected annotation
    // (often the one just made) is let go, so the next pick is only for the next ones.
    if (hasSelection && (key === "highlightColor" || key === "inkColor")) editorManager?.unselectAll();
  }

  /** The tool whose options show: the selected annotation's, or the tool in use. */
  let optionsTool = $derived.by((): OptionsTool | null => {
    if (hasSelection && reportedTool) return reportedTool;
    if (!pdfjs) return null;
    const t = pdfjs.lib.AnnotationEditorType;
    return editorMode === t.HIGHLIGHT ? "HIGHLIGHT" : editorMode === t.FREETEXT ? "FREETEXT" : editorMode === t.INK ? "INK" : null;
  });
  let optionValues = $derived(hasSelection ? { ...readerPrefs.tools, ...reported } : readerPrefs.tools);

  // Keys

  function typing(target: EventTarget | null) {
    const el = target as HTMLElement | null;
    return !!el && (el.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(el.tagName));
  }

  function onkeydown(event: KeyboardEvent) {
    if (!viewer || !active || event.defaultPrevented) return;
    const ctrl = event.ctrlKey || event.metaKey;
    if (ctrl && event.key.toLowerCase() === "p") {
      event.preventDefault();
      print();
    } else if (ctrl && event.key.toLowerCase() === "l") {
      event.preventDefault();
      onTogglePresent?.();
    } else if (ctrl && event.key.toLowerCase() === "f") {
      event.preventDefault();
      openFind();
    } else if (event.key === "F3" || (ctrl && event.key.toLowerCase() === "g")) {
      event.preventDefault();
      if (!findOpen) openFind();
      else find(true, event.shiftKey);
    } else if (ctrl && (event.key === "=" || event.key === "+")) {
      event.preventDefault();
      zoomBy(1);
    } else if (ctrl && event.key === "-") {
      event.preventDefault();
      zoomBy(-1);
    } else if (ctrl && event.key === "0") {
      event.preventDefault();
      setZoom("auto");
    } else if (event.key === "Escape" && presenting) {
      event.preventDefault();
      onTogglePresent?.();
    } else if (event.key === "Escape" && findOpen) {
      event.preventDefault();
      closeFind();
    } else if (typing(event.target)) {
      return;
    } else if (presenting && [" ", "PageDown", "ArrowDown", "Enter"].includes(event.key) && !event.shiftKey) {
      event.preventDefault();
      viewer.nextPage();
    } else if (presenting && (["PageUp", "ArrowUp", "Backspace"].includes(event.key) || (event.key === " " && event.shiftKey))) {
      event.preventDefault();
      viewer.previousPage();
    } else if (event.key === "Home" && !ctrl) {
      event.preventDefault();
      goTo(1);
    } else if (event.key === "End" && !ctrl) {
      event.preventDefault();
      goTo(pageCount);
    } else if (event.key === "ArrowRight" || event.key === "ArrowLeft") {
      // Page by page, or when the whole page width is in view, arrows turn pages.
      if (event.altKey) return; // Alt+Left goes back to the library.
      if (scrollMode === 3 || container.scrollWidth <= container.clientWidth) {
        event.preventDefault();
        viewer[event.key === "ArrowRight" ? "nextPage" : "previousPage"]();
      }
    }
  }

  const scrollModes: { mode: number; label: string; icon: IconName }[] = [
    { mode: 0, label: "Vertical", icon: "scroll-vertical" },
    { mode: 2, label: "Wrapped", icon: "scroll-wrapped" },
    { mode: 1, label: "Horizontal", icon: "scroll-horizontal" },
    { mode: 3, label: "Page by page", icon: "scroll-page" },
  ];
  const spreadModes = [
    { mode: 0, label: "Single pages" },
    { mode: 1, label: "Two pages (odd)" },
    { mode: 2, label: "Two pages (even, like a book)" },
  ];
</script>

<svelte:window {onkeydown} onclick={() => (menu = null)} />

<!-- Presenting, the pointer is a laser dot, which stays while it rests; with a tool on, it is the
     tool's pointer, which hides when it rests. -->
<div
  class="reader"
  class:presenting
  class:laser={presenting && editorMode <= 0}
  class:idle={presenting && editorMode > 0 && pointerIdle}
  style:--laser-cursor={LASER_CURSOR}
>
  <div class="toolbar" role="toolbar" aria-label="Reader">
    <div class="group">
      <button class="icon-btn" class:on={sidebarOpen} aria-pressed={sidebarOpen} aria-label="Sidebar" title="Pages and outline" onclick={() => (sidebarOpen = !sidebarOpen)}>
        <Icon name="sidebar" />
      </button>
    </div>

    <div class="group">
      <button class="icon-btn" aria-label="Previous page" title="Previous page" disabled={page <= 1} onclick={() => viewer?.previousPage()}>
        <Icon name="chevron-up" />
      </button>
      <button class="icon-btn" aria-label="Next page" title="Next page" disabled={page >= pageCount} onclick={() => viewer?.nextPage()}>
        <Icon name="chevron-down" />
      </button>
      <input
        class="field page"
        bind:this={pageInput}
        bind:value={pageText}
        aria-label="Page number"
        inputmode="numeric"
        onfocus={(e) => e.currentTarget.select()}
        onblur={() => (pageText = String(page))}
        onkeydown={(e) => {
          if (e.key === "Enter") submitPage();
          if (e.key === "Escape") {
            pageText = String(page);
            e.currentTarget.blur();
          }
        }}
      />
      <span class="muted count">of {pageCount || "…"}</span>
    </div>

    <div class="group">
      <button class="icon-btn" aria-label="Zoom out" title="Zoom out (Ctrl+-)" onclick={() => zoomBy(-1)}><Icon name="minus" /></button>
      <select class="field zoom" aria-label="Zoom" value={scalePreset || "custom"} onchange={(e) => setZoom(e.currentTarget.value)}>
        {#each zoomPresets as z (z.value)}<option value={z.value}>{z.label}</option>{/each}
        <option disabled>──────</option>
        {#each zoomSteps as s (s)}<option value={String(s)}>{Math.round(s * 100)}%</option>{/each}
        {#if !scalePreset || !zoomPresets.some((z) => z.value === scalePreset)}
          <option value="custom" hidden>{zoomLabel}</option>
        {/if}
      </select>
      <button class="icon-btn" aria-label="Zoom in" title="Zoom in (Ctrl+=)" onclick={() => zoomBy(1)}><Icon name="plus" /></button>
    </div>

    <div class="group layout-group">
      <div class="menu-anchor">
        <button
          class="icon-btn"
          class:on={menu === "layout"}
          aria-label="Page layout"
          aria-haspopup="menu"
          aria-expanded={menu === "layout"}
          title="Page layout"
          onclick={(e) => {
            e.stopPropagation();
            menu = menu === "layout" ? null : "layout";
          }}
        >
          <Icon name={scrollModes.find((m) => m.mode === scrollMode)?.icon ?? "scroll-vertical"} />
        </button>
        {#if menu === "layout"}
          <div class="menu" role="menu" tabindex="-1" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.key === "Escape" && (menu = null)}>
            <div class="menu-title">Scrolling</div>
            {#each scrollModes as m (m.mode)}
              <button role="menuitemradio" aria-checked={scrollMode === m.mode} class:on={scrollMode === m.mode} onclick={() => setScroll(m.mode)}>
                <Icon name={m.icon} size={14} />{m.label}
              </button>
            {/each}
            <div class="menu-title">Pages</div>
            {#each spreadModes as m (m.mode)}
              <button role="menuitemradio" aria-checked={spreadMode === m.mode} class:on={spreadMode === m.mode} onclick={() => setSpread(m.mode)}>
                <span class="check">{#if spreadMode === m.mode}<Icon name="check" size={14} />{/if}</span>{m.label}
              </button>
            {/each}
          </div>
        {/if}
      </div>
      <button class="icon-btn" aria-label="Present" title="Present full screen (Ctrl+L)" onclick={() => onTogglePresent?.()}><Icon name="present" /></button>
      <button class="icon-btn rotate" aria-label="Rotate" title="Rotate clockwise" onclick={rotate}><Icon name="rotate" /></button>
    </div>

    <div class="group tools" role="radiogroup" aria-label="Annotation tools">
      {#each tools as t (t.id)}
        {@const on = pdfjs ? editorMode === pdfjs.lib.AnnotationEditorType[t.id] || (t.id === "NONE" && editorMode <= 0) : t.id === "NONE"}
        <button class="icon-btn" class:on role="radio" aria-checked={on} aria-label={t.label} title={t.label} onclick={() => setTool(t.id)}>
          <Icon name={t.icon} />
        </button>
      {/each}
    </div>

    {#if optionsTool}
      <div class="group tool-options">
        <ToolOptions tool={optionsTool} values={optionValues} onChange={changeOption} />
      </div>
    {/if}

    <div class="spacer"></div>

    <button class="icon-btn" aria-label="Print" title="Print (Ctrl+P)" disabled={!doc || !!printing} onclick={print}>
      <Icon name="print" />
    </button>
    <button class="icon-btn" class:on={notesOpen} aria-pressed={notesOpen} aria-label="Notes" title="Annotations in this PDF" onclick={() => (notesOpen = !notesOpen)}>
      <Icon name="notes" />
    </button>
    <button class="icon-btn" class:on={findOpen} aria-pressed={findOpen} aria-label="Find" title="Find (Ctrl+F)" onclick={() => (findOpen ? closeFind() : openFind())}>
      <Icon name="search" />
    </button>
  </div>

  {#if findOpen}
    <div class="findbar" role="search">
      <Icon name="search" size={14} />
      <input
        class="field find"
        bind:this={findInput}
        bind:value={query}
        placeholder="Find in document"
        aria-label="Find in document"
        spellcheck="false"
        oninput={() => find(false)}
        onkeydown={(e) => {
          if (e.key === "Enter") {
            e.preventDefault();
            find(true, e.shiftKey);
          }
        }}
      />
      <button class="icon-btn" aria-label="Previous match" title="Previous (Shift+Enter)" disabled={!query} onclick={() => find(true, true)}><Icon name="chevron-up" /></button>
      <button class="icon-btn" aria-label="Next match" title="Next (Enter)" disabled={!query} onclick={() => find(true)}><Icon name="chevron-down" /></button>
      <button class="icon-btn" class:on={caseSensitive} aria-pressed={caseSensitive} aria-label="Match case" title="Match case" onclick={() => { caseSensitive = !caseSensitive; find(false); }}>
        <Icon name="case" />
      </button>
      <button class="icon-btn" class:on={entireWord} aria-pressed={entireWord} aria-label="Whole words" title="Whole words" onclick={() => { entireWord = !entireWord; find(false); }}>
        <Icon name="whole-word" />
      </button>
      <span class="find-status" role="status">
        {#if query && matches.total}{matches.current} of {matches.total}{/if}
        {#if findStatus}<span class="muted">{matches.total ? " · " : ""}{findStatus}</span>{/if}
      </span>
      <div class="spacer"></div>
      <button class="icon-btn" aria-label="Close find" title="Close (Esc)" onclick={closeFind}><Icon name="x" size={14} /></button>
    </div>
  {/if}

  <div class="body">
    {#if sidebarOpen}
      <aside class="side-panel" style:width="{sidebarWidth}px">
        <div class="tabs" role="tablist">
          <button role="tab" aria-selected={sidebarTab === "pages"} class:on={sidebarTab === "pages"} onclick={() => (sidebarTab = "pages")}>Pages</button>
          <button role="tab" aria-selected={sidebarTab === "outline"} class:on={sidebarTab === "outline"} onclick={() => (sidebarTab = "outline")}>Outline</button>
        </div>
        <div class="side-scroll" role="tabpanel">
          {#if sidebarTab === "pages" && doc}
            <Thumbnails {doc} current={page} {rotation} width={Math.max(120, sidebarWidth - 80)} onGo={goTo} />
          {:else if sidebarTab === "outline"}
            {#if outline.length}
              <Outline items={outline} current={outlineCurrent} onGo={goToOutline} />
            {:else}
              <p class="muted empty">This document has no outline.</p>
            {/if}
          {/if}
        </div>
        <PanelResizer
          bind:width={sidebarWidth}
          min={SIDEBAR_WIDTH.min}
          max={SIDEBAR_WIDTH.max}
          initial={SIDEBAR_WIDTH.default}
          edge="right"
          label="Resize the pages and outline panel"
          onDone={(w) => setReaderPrefs({ sidebarWidth: w })}
        />
      </aside>
    {/if}

    <div class="stage">
      <!-- PDF.js needs an absolutely positioned, scrolling container with the viewer inside. -->
      <div class="container" bind:this={container} tabindex="-1" {onwheel} onclick={presentClick} onpointermove={wakePointer} role="presentation">
        <div class="pdfViewer"></div>
      </div>
      {#if loading && !failed}
        <div class="overlay muted" role="status">Opening…</div>
      {/if}
      {#if printing}
        <div class="printing" role="status">
          <span>Preparing {printing.total === 1 ? "the page" : "pages"} for printing… {printing.done} of {printing.total}</span>
          <button class="btn" onclick={() => printing && (printing.cancelled = true)}>Cancel</button>
        </div>
      {/if}
      {#if failed}
        <div class="overlay" role="alert"><Icon name="alert" /> {failed}</div>
      {/if}
      <!-- Always in the page, as PDF.js links each Comment button to it. -->
      <div
        class="comment-box"
        role="dialog"
        aria-label={commentBox?.text ? "Edit comment" : "Add a comment"}
        hidden={!commentBox}
        bind:this={commentBoxEl}
        style:left="{commentBox?.left ?? 0}px"
        style:top="{commentBox?.top ?? 0}px"
        style:--note={commentBox?.color ?? "var(--accent)"}
      >
        {#if commentBox}
          <div class="comment-title">{commentBox.text ? "Edit comment" : "Add a comment"}</div>
          <textarea
            class="field"
            bind:this={commentInput}
            bind:value={commentBox.value}
            placeholder="Write a comment"
            rows="4"
            style:height={commentBox.height ? `${Math.max(80, commentBox.height)}px` : undefined}
            onkeydown={commentKeys}
          ></textarea>
          <div class="comment-actions">
            <span class="muted hint">Ctrl+Enter to save</span>
            <button class="btn" onclick={() => comments?.cancel()}>Cancel</button>
            <button class="btn primary" disabled={commentBox.value === commentBox.text} onclick={() => comments?.save(commentBox!.value)}>
              {commentBox.text ? "Save" : "Add"}
            </button>
          </div>
        {/if}
      </div>
      {#if passwordPrompt}
        <form
          class="password"
          onsubmit={(e) => {
            e.preventDefault();
            passwordPrompt?.submit(password);
          }}
        >
          <label for="pdf-password">{passwordPrompt.retry ? "That password is not right. Try again:" : "This PDF needs a password:"}</label>
          <!-- svelte-ignore a11y_autofocus -->
          <input id="pdf-password" class="field" type="password" bind:value={password} autofocus />
          <button class="btn primary" type="submit">Open</button>
        </form>
      {/if}
    </div>

    {#if notesOpen}
      <aside class="notes-panel" aria-label="Notes" style:width="{notesWidth}px">
        <PanelResizer
          bind:width={notesWidth}
          min={NOTES_WIDTH.min}
          max={NOTES_WIDTH.max}
          initial={NOTES_WIDTH.default}
          edge="left"
          label="Resize the notes panel"
          onDone={(w) => setReaderPrefs({ notesWidth: w })}
        />
        <header>
          <h2>Notes{#if listed?.length} <span class="count">{listed.length}</span>{/if}</h2>
          <button class="icon-btn" aria-label="Close notes" title="Close" onclick={() => (notesOpen = false)}><Icon name="x" size={13} /></button>
        </header>
        <div class="notes-scroll">
          <AnnotationList items={listed} loading={annotationsLoading} {modified} onGo={goToAnnotation} />
        </div>
      </aside>
    {/if}
  </div>
</div>

<style>
  .reader {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    container-type: inline-size;
  }

  /* In narrow windows, the toolbar keeps what is used most. */
  @container (max-width: 760px) {
    .tool-options {
      display: none !important;
    }
  }

  @container (max-width: 560px) {
    .tools,
    .rotate {
      display: none !important;
    }
  }

  @container (max-width: 420px) {
    .count,
    .layout-group {
      display: none !important;
    }

    .zoom {
      width: 84px !important;
    }
  }

  .toolbar,
  .findbar {
    display: flex;
    align-items: center;
    gap: 4px;
    flex: none;
    min-height: 38px;
    padding: 0 8px;
    border-bottom: 1px solid var(--line);
    background: var(--panel);
    overflow-x: auto;
    scrollbar-width: none;
  }

  .group {
    display: flex;
    align-items: center;
    gap: 2px;
    padding-right: 6px;
    margin-right: 2px;
    border-right: 1px solid var(--line);
  }

  .spacer {
    flex: 1;
  }

  .page {
    width: 48px;
    height: 26px;
    text-align: center;
    font-variant-numeric: tabular-nums;
  }

  .count {
    padding: 0 4px;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }

  .zoom {
    width: 112px;
    height: 26px;
    padding: 0 4px;
  }

  .menu-anchor {
    position: relative;
  }

  .menu {
    position: fixed;
    z-index: 20;
    display: flex;
    flex-direction: column;
    min-width: 220px;
    margin-top: 4px;
    padding: 4px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--raised);
    box-shadow: var(--shadow);
  }

  .menu-title {
    padding: 6px 8px 2px;
    color: var(--muted);
    font-size: 11px;
    font-weight: 600;
  }

  .menu button {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 28px;
    padding: 0 8px;
    border: 0;
    border-radius: var(--radius);
    background: none;
    text-align: left;
  }

  .menu button:hover {
    background: var(--hover);
  }

  .menu button.on {
    color: var(--accent);
    font-weight: 600;
  }

  .check {
    display: inline-grid;
    width: 14px;
  }

  .findbar {
    gap: 6px;
    background: var(--bg);
  }

  .find {
    width: min(320px, 40vw);
    height: 26px;
  }

  .find-status {
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }

  .body {
    display: flex;
    flex: 1;
    min-height: 0;
  }

  /* Not "sidebar": PDF.js 6 styles that class name itself (rounded, with a shadow). */
  .side-panel {
    position: relative;
    display: flex;
    flex-direction: column;
    flex: none;
    border-right: 1px solid var(--line);
    background: var(--panel);
  }

  .tabs {
    display: flex;
    gap: 2px;
    padding: 6px 6px 0;
    border-bottom: 1px solid var(--line);
  }

  .tabs button {
    flex: 1;
    height: 28px;
    border: 0;
    border-bottom: 2px solid transparent;
    background: none;
    color: var(--muted);
  }

  .tabs button.on {
    border-bottom-color: var(--accent);
    color: var(--fg);
    font-weight: 600;
  }

  .side-scroll {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 4px;
  }

  .empty {
    padding: 12px;
  }

  /* Notes: their own panel on the right. */
  .notes-panel {
    position: relative;
    display: flex;
    flex-direction: column;
    flex: none;
    border-left: 1px solid var(--line);
    background: var(--panel);
  }

  .notes-panel header {
    display: flex;
    align-items: center;
    gap: 6px;
    flex: none;
    height: 36px;
    padding: 0 4px 0 12px;
    border-bottom: 1px solid var(--line);
  }

  .notes-panel h2 {
    flex: 1;
    margin: 0;
    font-size: 13px;
  }

  .notes-panel .count {
    color: var(--muted);
    font-weight: 400;
  }

  .notes-scroll {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 4px;
  }

  /* In a narrow window, the panel floats over the page instead of squeezing it. */
  @container (max-width: 620px) {
    .notes-panel {
      position: absolute;
      top: 0;
      right: 0;
      bottom: 0;
      z-index: 8;
      max-width: calc(100% - 40px);
      box-shadow: var(--shadow);
    }
  }

  .stage {
    position: relative;
    flex: 1;
    min-width: 0;
  }

  .container {
    position: absolute;
    inset: 0;
    overflow: auto;
    outline: none;
    background: color-mix(in srgb, var(--fg) 6%, var(--bg));
    user-select: text;
    -webkit-user-select: text;
  }

  .overlay {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    pointer-events: none;
  }

  .printing {
    position: absolute;
    top: 16px;
    left: 50%;
    translate: -50% 0;
    z-index: 15;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px 8px 8px 14px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--raised);
    box-shadow: var(--shadow);
    font-variant-numeric: tabular-nums;
  }

  .password {
    position: absolute;
    top: 30%;
    left: 50%;
    translate: -50% 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: min(320px, 90%);
    padding: 16px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--raised);
    box-shadow: var(--shadow);
  }

  /* Presenting: the page alone, on black. */
  .presenting > .toolbar,
  .presenting > .findbar,
  .presenting .side-panel,
  .presenting .notes-panel {
    display: none;
  }

  .presenting .container {
    background: #000;
  }

  .presenting .container :global(.pdfViewer .page) {
    margin: 0 auto;
    box-shadow: none;
  }

  .presenting.idle .container {
    cursor: none;
  }

  .laser .container,
  .laser .container :global(*) {
    cursor: var(--laser-cursor) !important;
  }

  /* Set by Firefox's viewer.css, which is not loaded here. */
  .container {
    --comment-edit-button-icon: url(/pdfjs/images/comment-editButton.svg);
  }

  /* A comment, in the app's colors (the background is tinted with the annotation's color). */
  .container :global(.commentPopup) {
    --comment-fg-color: var(--fg);
    --comment-date-fg-color: var(--muted);
    --comment-bg-color: var(--raised);
    --comment-border-color: var(--line);
    --divider-color: var(--line);
    color: var(--fg);
  }

  /* PDF.js hides these with a class that Firefox's viewer.css styles. */
  .container :global(:is(.commentPopup, .commentPopupButtons, .annotationCommentButton).hidden) {
    display: none !important;
  }

  /* The comment's Edit and Delete buttons. Firefox colors them in viewer.css; without it the
     icons vanished when pointed at. */
  .container :global(.commentPopup) {
    --button-comment-hover-bg: color-mix(in srgb, var(--fg) 12%, transparent);
    --button-comment-active-bg: color-mix(in srgb, var(--fg) 20%, transparent);
    --button-comment-hover-color: var(--fg);
    --button-comment-active-color: var(--fg);
  }

  .container :global(.commentPopup .commentPopupButtons > button::before) {
    background-color: var(--fg);
  }

  /* The marker by an annotation with a comment. The page under it may be white or dark (the
     theme's), so it is a solid chip in the accent color, edged dark and ringed light to stand
     out on either. (PDF.js tints it with the annotation's color, which faded into light pages.) */
  .container :global(:is(.annotationLayer, .annotationEditorLayer) .annotationCommentButton) {
    /* A dark edge shows on light pages, the light ring on dark ones. */
    border: 1px solid rgb(0 0 0 / 0.4);
    background-color: var(--accent) !important;
    box-shadow:
      0 0 0 1.5px rgb(255 255 255 / 0.75),
      0 1px 4px rgb(0 0 0 / 0.45);
  }

  .container :global(:is(.annotationLayer, .annotationEditorLayer) .annotationCommentButton::before) {
    background-color: var(--accent-fg) !important;
  }

  .container :global(:is(.annotationLayer, .annotationEditorLayer) .annotationCommentButton:hover) {
    filter: brightness(1.12);
  }

  .container :global(:is(.annotationLayer, .annotationEditorLayer) .annotationCommentButton.selected) {
    box-shadow:
      0 0 0 1.5px rgb(255 255 255 / 0.75),
      0 0 0 3.5px var(--accent),
      0 1px 4px rgb(0 0 0 / 0.45);
  }

  /* PDF.js's pop-up on a selected annotation, and its comments, in the app's type. (Inherited
     from the page, the line height was so tall that the pop-up's icons fell out of their buttons.) */
  .container :global(:is(.editToolbar, .commentPopup, .annotationCommentButton)) {
    font-family: var(--font-ui);
    font-size: 13px;
    line-height: normal;
  }

  .comment-box {
    position: fixed;
    /* Above the pages and anything PDF.js puts on them. */
    z-index: 1000;
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: 320px;
    padding: 10px;
    border: 1px solid var(--line);
    border-top: 3px solid var(--note);
    border-radius: 10px;
    background: var(--raised);
    box-shadow: 0 8px 28px rgb(0 0 0 / 0.25);
  }

  .comment-box[hidden] {
    display: none;
  }

  .comment-title {
    font-weight: 600;
  }

  .comment-box textarea {
    height: auto;
    min-height: 80px;
    padding: 6px 8px;
    resize: vertical;
    font: inherit;
  }

  .comment-actions {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 6px;
  }

  .comment-actions .hint {
    margin-right: auto;
    font-size: 12px;
  }

  /* PDF.js's pages: a little room around them, and its page shadow in the theme's line color. */
  .container :global(.pdfViewer .page) {
    border: 0;
    margin: 12px auto;
    box-shadow: 0 0 0 1px var(--line), var(--shadow);
  }

  .container :global(.pdfViewer.scrollHorizontal .page),
  .container :global(.pdfViewer.scrollWrapped .page) {
    margin: 12px 6px;
  }
</style>
