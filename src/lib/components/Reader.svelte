<script lang="ts">
  // The reader: Billy's own bar on top of the PDF view (PDF.js, with the same toolbar and
  // panels as Expedite's reader).
  //
  // PDF.js gets the document through a range transport: it asks for the byte ranges it needs
  // and Billy's backend reads them from disk, so big books open quickly and nothing is served
  // over a URL. Annotations are saved by Billy.
  import { onDestroy, onMount } from "svelte";
  import { ask } from "@tauri-apps/plugin-dialog";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { api, type Doc, type OpenInfo, type PdfSource, type SavedPdf } from "$lib/api";
  import { displayName, formatSize } from "$lib/view";
  import Icon from "./Icon.svelte";
  import ContextMenu, { type MenuEntry } from "./ContextMenu.svelte";
  import PdfView, { type ViewPlace } from "$lib/pdf/PdfView.svelte";
  import type { PdfSource as Bytes } from "$lib/pdf/pdfjs";

  interface Props {
    doc: Doc;
    /** The documents before and after this one in its folder, if any. */
    prev: Doc | null;
    next: Doc | null;
    onClose: () => void;
    /** Opens another document in place of this one. */
    onGo: (doc: Doc) => void;
    /** Called after something that the library view shows has changed. */
    onChanged: () => void;
    onToggleRead: (doc: Doc) => void;
    onToggleFavorite: (doc: Doc) => void;
    onError: (message: string) => void;
  }

  let { doc, prev, next, onClose, onGo, onChanged, onToggleRead, onToggleFavorite, onError: reportError }: Props = $props();

  // Messages show in the reader's own bar; the library's status bar is hidden underneath.
  let message = $state<{ text: string; error: boolean } | null>(null);
  let messageTimer: ReturnType<typeof setTimeout> | undefined;
  /** Shows a message in the reader's bar. With `sticky`, it stays until the next message. */
  function show(text: string, error = false, sticky = false) {
    message = { text, error };
    clearTimeout(messageTimer);
    if (!sticky) messageTimer = setTimeout(() => (message = null), error ? 8000 : 6000);
  }

  /** Files above this size take a while to save, because PDF.js reads all of them first. */
  const LARGE = 100 * 1024 * 1024;

  /** For large files, says that the action may take a while, until it finishes. */
  function noteIfLarge(action: string) {
    const size = Math.max(info?.originalSize ?? 0, info?.annotatedSize ?? 0);
    if (size > LARGE) {
      show(`${action}… This file is large (${formatSize(size)}), so it can take a minute or two.`, false, true);
    }
  }
  const onNotice = (text: string) => show(text);
  const onError = (text: string) => {
    show(text, true);
    reportError(text);
  };

  let view: PdfView | undefined = $state();
  let info = $state<OpenInfo | null>(null);
  let source = $state<PdfSource>("original");
  /** What the PDF view shows; a new value opens it afresh. */
  let opened = $state<{ bytes: Bytes; startPage: number | null; startPlace: ViewPlace | null; key: number } | null>(null);
  let currentPage = 1;
  let dirty = $state(false);
  let busy = $state(false);
  let presenting = $state(false);
  let choice = $state<"changed" | "unsaved" | null>(null);
  let choose: ((answer: string) => void) | null = null;
  let menu = $state<{ x: number; y: number; entries: MenuEntry[] } | null>(null);
  let pageTimer: ReturnType<typeof setTimeout> | undefined;

  function onKeydown(event: KeyboardEvent) {
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "s") {
      event.preventDefault();
      event.stopImmediatePropagation();
      save();
    } else if (event.altKey && event.key === "ArrowLeft") {
      event.preventDefault();
      event.stopImmediatePropagation();
      close();
    } else if (
      event.ctrlKey &&
      event.shiftKey &&
      !event.altKey &&
      (event.key === "ArrowLeft" || event.key === "ArrowRight") &&
      !presenting &&
      !typing(event.target)
    ) {
      // In a text field, Ctrl+Shift+Left and Right select by words, as usual. (Ctrl+Left and
      // Right are PDF.js's, for moving the selected annotation.)
      event.preventDefault();
      event.stopImmediatePropagation();
      const to = event.key === "ArrowLeft" ? prev : next;
      if (to) go(to);
    }
  }

  function typing(target: EventTarget | null) {
    const el = target as HTMLElement | null;
    return !!el && (el.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(el.tagName));
  }
  /** Asks one of the in-reader questions and waits for the answer. */
  function askChoice(kind: "changed" | "unsaved"): Promise<string> {
    choice = kind;
    return new Promise((resolve) => {
      choose = (answer) => {
        choice = null;
        choose = null;
        resolve(answer);
      };
    });
  }

  /** Opens a version of the document: at a page, or exactly where the reader was. */
  async function open(which: PdfSource, at?: number | ViewPlace | null) {
    if (!info) return;
    source = which;
    const fileId = info.fileId;
    const size = which === "annotated" ? info.annotatedSize! : info.originalSize;
    const bytes: Bytes = {
      size,
      read: async (begin, end) => new Uint8Array(await api.readPdf(fileId, which, begin, end - begin)),
    };
    const startPlace = at && typeof at === "object" ? at : null;
    const startPage = startPlace ? startPlace.page : ((at as number | undefined) ?? info.lastPage ?? null);
    currentPage = startPage ?? 1;
    dirty = false;
    opened = { bytes, startPage, startPlace, key: (opened?.key ?? 0) + 1 };
  }

  /** A page change not yet stored: it is stored after a short rest, or on leaving. */
  let pendingPage: (() => void) | null = null;
  function onPage(pageNumber: number) {
    currentPage = pageNumber;
    clearTimeout(pageTimer);
    const fileId = doc.fileId;
    pendingPage = () => {
      pendingPage = null;
      api.setLastPage(fileId, pageNumber).catch(() => {});
    };
    pageTimer = setTimeout(() => pendingPage?.(), 500);
  }

  /** Presenting fills the screen: the window goes full screen, and Billy's bars step aside. */
  async function togglePresent() {
    presenting = !presenting;
    try {
      await getCurrentWindow().setFullscreen(presenting);
    } catch {
      // Not in a Tauri window (the development mock): the view still presents in the window.
    }
  }

  /** Bytes of the open version that are sent along with an appended save, as a check. */
  const PROBE = 4096;

  /**
   * The document with its annotations, ready to send. PDF.js saves annotations by appending
   * to the version that was open, so usually only the appended bytes are sent and Billy copies
   * the rest from disk. That keeps saving cheap even for books of hundreds of megabytes.
   */
  async function currentSave(): Promise<SavedPdf> {
    const data = await view?.saveBytes();
    if (!data) throw new Error("The document is not open yet.");
    const baseLen = (source === "annotated" ? info?.annotatedSize : info?.originalSize) ?? 0;
    if (baseLen > PROBE && data.length > baseLen) {
      const body = new Uint8Array(PROBE + data.length - baseLen);
      body.set(data.subarray(baseLen - PROBE, baseLen), 0);
      body.set(data.subarray(baseLen), PROBE);
      return {
        body,
        headers: { mode: "append", source, "base-length": String(baseLen), "probe-length": String(PROBE) },
      };
    }
    return { body: new Uint8Array(data), headers: { mode: "full", source } };
  }

  function markSaved() {
    view?.markSaved();
    dirty = false;
  }

  /** Saves the annotations in Billy's own folder. */
  async function save(): Promise<boolean> {
    if (!view || !opened || busy) return false;
    busy = true;
    noteIfLarge("Saving annotations");
    try {
      await api.saveAnnotations(doc.fileId, await currentSave());
      markSaved();
      doc.annotated = true;
      onChanged();
      // Reopen the saved version where the reader is, so later changes (deleting an annotation
      // just saved, say) build on it.
      const place = view?.currentPlace() ?? currentPage;
      info = await api.openDocument(doc.fileId);
      await open("annotated", place);
      onNotice("Annotations saved in Billy. The original file is unchanged.");
      return true;
    } catch (err) {
      onError(String(err));
      return false;
    } finally {
      busy = false;
    }
  }

  async function saveToOriginal() {
    if (!view || !info) return;
    const large = info.originalSize > LARGE ? `\n\nThis file is large (${formatSize(info.originalSize)}), so saving can take a minute or two.` : "";
    const confirmed = await ask(
      `Write the annotations into the original file?\n\n${info.path}\n\nThis changes the file in your folder, and other PDF readers will show the annotations. Billy's saved annotations for it are then removed.${large}`,
      { title: "Save to original file", kind: "warning", okLabel: "Save to original", cancelLabel: "Cancel" },
    );
    if (!confirmed) return;
    busy = true;
    noteIfLarge("Saving to the original file");
    const page = view?.currentPlace() ?? currentPage;
    try {
      await api.saveToOriginal(doc.fileId, await currentSave());
      markSaved();
      doc.annotated = false;
      onChanged();
      onNotice("Annotations saved into the original file.");
      // The file on disk changed, so read it afresh.
      info = await api.openDocument(doc.fileId);
      await open("original", page);
    } catch (err) {
      onError(String(err));
    } finally {
      busy = false;
    }
  }

  async function exportCopy() {
    if (!view) return;
    busy = true;
    noteIfLarge("Preparing the copy");
    try {
      const path = await api.exportCopy(doc.fileId, await currentSave());
      if (path) onNotice(`Exported to ${path}`);
      else message = null;
    } catch (err) {
      onError(String(err));
    } finally {
      busy = false;
    }
  }

  async function discard() {
    const confirmed = await ask(
      "Discard the annotations Billy saved for this document?\n\nThey will be lost. The original file is not touched.",
      { title: "Discard annotations", kind: "warning", okLabel: "Discard", cancelLabel: "Cancel" },
    );
    if (!confirmed) return;
    const page = view?.currentPlace() ?? currentPage;
    try {
      await api.discardAnnotations(doc.fileId);
      doc.annotated = false;
      onChanged();
      info = await api.openDocument(doc.fileId);
      await open("original", page);
    } catch (err) {
      onError(String(err));
    }
  }

  /** Asks about unsaved annotations, if any; false when the reader should stay. */
  async function readyToLeave(): Promise<boolean> {
    if (!dirty) return true;
    const answer = await askChoice("unsaved");
    if (answer === "cancel") return false;
    if (answer === "save" && !(await save())) return false;
    return true;
  }

  export async function close() {
    if (await readyToLeave()) onClose();
  }

  /** Opens the previous or next document in the folder. */
  async function go(to: Doc) {
    if (busy || !(await readyToLeave())) return;
    onGo(to);
  }

  function openSaveMenu(event: MouseEvent) {
    const rect = (event.currentTarget as HTMLElement).getBoundingClientRect();
    menu = {
      x: rect.left,
      y: rect.bottom + 4,
      entries: [
        { label: "Save annotations (Ctrl+S)", icon: "check", disabled: !dirty, action: save },
        { label: "Save to original file…", icon: "alert", action: saveToOriginal },
        { label: "Export copy…", icon: "external", action: exportCopy },
        "separator",
        { label: "Discard annotations…", icon: "x", disabled: !doc.annotated, action: discard },
      ],
    };
  }

  function onParentKeydown(event: KeyboardEvent) {
    if (choice || menu) return;
    onKeydown(event);
  }

  onMount(async () => {
    window.addEventListener("keydown", onParentKeydown, true);
    try {
      info = await api.openDocument(doc.fileId);
    } catch (err) {
      onError(String(err));
      onClose();
      return;
    }
    let which: PdfSource = info.annotatedSize !== null ? "annotated" : "original";
    if (info.annotatedSize !== null && info.originalChanged) {
      which = (await askChoice("changed")) === "original" ? "original" : "annotated";
    }
    if (info.annotationsBroken) {
      show(
        "This file was replaced after you annotated it, so Billy can't show your annotations on it. They are kept until you discard them.",
        true,
        true,
      );
    }
    await open(which);
  });

  onDestroy(() => {
    window.removeEventListener("keydown", onParentKeydown, true);
    clearTimeout(pageTimer);
    pendingPage?.();
    clearTimeout(messageTimer);
    if (presenting) getCurrentWindow().setFullscreen(false).catch(() => {});
  });
</script>

<div class="reader" class:presenting>
  {#if !presenting}
  <header>
    <button class="icon-btn" title="Back to the library (Alt+Left)" aria-label="Back to the library" onclick={close}>
      <Icon name="arrow-left" />
    </button>
    <div class="nav">
      <button
        class="icon-btn"
        title={prev ? `Previous in this folder: ${displayName(prev)} (Ctrl+Shift+Left)` : "No previous file in this folder"}
        aria-label="Previous file in this folder"
        disabled={!prev}
        onclick={() => prev && go(prev)}
      >
        <Icon name="chevron-left" />
      </button>
      <button
        class="icon-btn"
        title={next ? `Next in this folder: ${displayName(next)} (Ctrl+Shift+Right)` : "No next file in this folder"}
        aria-label="Next file in this folder"
        disabled={!next}
        onclick={() => next && go(next)}
      >
        <Icon name="chevron-right" />
      </button>
    </div>
    <div class="title" title={info?.path ?? doc.path}>
      <span class="name">{doc.title?.trim() || displayName(doc)}</span>
      {#if source === "annotated"}
        <span class="tag">With your annotations</span>
      {/if}
      {#if dirty}
        <span class="tag unsaved">Unsaved changes</span>
      {/if}
      {#if message}
        <span class="message" class:error={message.error} role="status">{message.text}</span>
      {/if}
    </div>
    <button
      class="toggle"
      class:on={doc.read}
      aria-pressed={doc.read}
      title={doc.read ? "Mark as unread" : "Mark as read"}
      onclick={() => onToggleRead(doc)}
    >
      <Icon name="check-circle" /> {doc.read ? "Read" : "Mark as read"}
    </button>
    <button
      class="icon-btn"
      class:on={doc.favorite}
      aria-pressed={doc.favorite}
      title={doc.favorite ? "Remove from favorites" : "Add to favorites"}
      aria-label={doc.favorite ? "Remove from favorites" : "Add to favorites"}
      onclick={() => onToggleFavorite(doc)}
    >
      <Icon name="star" filled={doc.favorite} />
    </button>
    <div class="save">
      <button class="btn primary" disabled={!dirty || busy} onclick={save} title="Save annotations in Billy's copy (Ctrl+S)">
        Save
      </button>
      <button class="btn more" aria-label="More save options" onclick={openSaveMenu} disabled={busy}>
        <Icon name="chevron-down" size={12} />
      </button>
    </div>
  </header>
  {/if}

  <div class="viewer">
    {#if opened}
      {#key opened.key}
        <PdfView
          bind:this={view}
          source={opened.bytes}
          name={doc.name}
          startPage={opened.startPage}
          startPlace={opened.startPlace}
          active={!choice && !menu}
          {presenting}
          {onPage}
          onModified={(m) => (dirty = m)}
          {onError}
          onTogglePresent={togglePresent}
        />
      {/key}
    {/if}
  </div>
</div>

{#if menu}
  <ContextMenu x={menu.x} y={menu.y} entries={menu.entries} onClose={() => (menu = null)} />
{/if}

{#if choice}
  <div class="scrim" role="presentation">
    <div class="question" role="alertdialog" aria-modal="true" aria-labelledby="question-title">
      {#if choice === "changed"}
        <h2 id="question-title">The original has changed</h2>
        <p>
          This file was changed after you annotated it. You can open the version you annotated, with your annotations,
          or the new version without them. Your annotations are kept either way.
        </p>
        <div class="buttons">
          <button class="btn" onclick={() => choose?.("original")}>Open the new version</button>
          <button class="btn primary" onclick={() => choose?.("annotated")}>Open with my annotations</button>
        </div>
      {:else}
        <h2 id="question-title">Save your annotations?</h2>
        <p>Billy saves them in its own copy. The original file is not changed.</p>
        <div class="buttons">
          <button class="btn" onclick={() => choose?.("cancel")}>Cancel</button>
          <button class="btn danger" onclick={() => choose?.("discard")}>Don't save</button>
          <button class="btn primary" onclick={() => choose?.("save")}>Save</button>
        </div>
      {/if}
    </div>
  </div>
{/if}

<style>
  /* Below Billy's title bar, which stays in view while reading. */
  .reader {
    position: fixed;
    inset: var(--titlebar-h) 0 0 0;
    z-index: 20;
    display: flex;
    flex-direction: column;
    background: var(--bg);
  }

  header {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 44px;
    padding: 0 10px;
    border-bottom: 1px solid var(--line);
    background: var(--panel);
  }

  .nav {
    display: flex;
    margin-right: 4px;
  }

  .nav .icon-btn:disabled {
    opacity: 0.35;
  }

  .title {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: 1;
    min-width: 0;
  }

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--font-display);
    font-size: 14px;
    font-weight: 600;
  }

  .tag {
    flex: none;
    padding: 1px 8px;
    border-radius: 999px;
    background: var(--hover);
    color: var(--muted);
    font-size: 11px;
  }

  .message {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--muted);
    font-size: 12px;
  }

  .message.error {
    color: var(--danger);
  }

  .tag.unsaved {
    background: color-mix(in srgb, var(--accent) 20%, transparent);
    color: var(--fg);
  }

  .toggle {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    padding: 0 10px 0 8px;
    border: 1px solid transparent;
    border-radius: var(--radius);
    background: transparent;
    color: var(--muted);
    white-space: nowrap;
  }

  .toggle:hover {
    background: var(--hover);
    color: var(--fg);
  }

  .toggle.on {
    color: var(--fg);
  }

  .icon-btn.on {
    color: var(--accent);
  }

  .save {
    display: flex;
  }

  .save .btn.primary {
    border-top-right-radius: 0;
    border-bottom-right-radius: 0;
  }

  .save .more {
    padding: 0 6px;
    border-left: 0;
    border-top-left-radius: 0;
    border-bottom-left-radius: 0;
  }

  .viewer {
    position: relative;
    flex: 1;
    min-height: 0;
  }

  /* Presenting: over Billy's title bar too, edge to edge. */
  .reader.presenting {
    inset: 0;
    z-index: 200;
    background: #000;
  }

  .scrim {
    position: fixed;
    inset: 0;
    z-index: 60;
    display: grid;
    place-items: center;
    background: rgb(0 0 0 / 0.35);
  }

  .question {
    width: min(460px, calc(100vw - 48px));
    padding: 18px 20px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--bg);
    box-shadow: 0 12px 40px rgb(0 0 0 / 0.3);
  }

  .question h2 {
    margin: 0 0 8px;
    font-size: 16px;
  }

  .question p {
    margin: 0 0 16px;
    color: var(--muted);
  }

  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
