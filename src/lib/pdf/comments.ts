// Comments on PDF annotations. PDF.js offers them (a Comment button on a highlight's pop-up, a
// small speech bubble beside an annotation that has one, its text when you point at that) when
// the viewer is given a comment manager. Firefox's own manager, web/comment_manager.js, is not part
// of pdfjs-dist, so this is Billy's, the same as Expedite's: its popup is a port of Firefox's
// CommentPopup, styled by pdf_viewer.css, and the box to write a comment in is PdfView's (see
// `onDialog`). PDF.js saves a comment into the file as the annotation's text, where other PDF
// readers show it too.
//
// Firefox's manager also has a sidebar of all the comments; Billy lists them in its Notes panel
// instead, so the sidebar calls do nothing here.

import type * as PdfjsLib from "pdfjs-dist";

type Lib = typeof PdfjsLib;

/** What PDF.js passes for an annotation: an editor (one made here) or an annotation already in
 *  the file. Both have these. */
/* eslint-disable @typescript-eslint/no-explicit-any */
type Annotation = any;
type UIManager = any;

/** A request to write or edit a comment, for PdfView to show its box. */
export interface CommentRequest {
  /** Where the box goes, in window coordinates. */
  x: number;
  y: number;
  text: string;
  /** The annotation's color, for the box's edge. */
  color: string | null;
  /** The height of the text the popup showed, so the box does not shrink when editing. */
  height?: number;
}

export class CommentManager {
  /** The element the box is in; PDF.js names it in the comment button's aria-controls. */
  dialogElement: HTMLElement | null = null;

  #lib: Lib;
  #popup: CommentPopup;
  #onDialog: (request: CommentRequest | null) => void;
  #editing: { editor: Annotation; uiManager: UIManager | null } | null = null;

  constructor(lib: Lib, onDialog: (request: CommentRequest | null) => void) {
    this.#lib = lib;
    this.#onDialog = onDialog;
    this.#popup = new CommentPopup(lib, this);
  }

  // The sidebar: not used (see above).
  setSidebarUiManager() {}
  showSidebar() {}
  hideSidebar() {}
  removeComments() {}
  selectComment() {}
  addComment() {}
  updateComment() {}

  toggleCommentPopup(editor: Annotation, isSelected: boolean, visibility?: boolean, isEditable?: boolean) {
    this.#popup.toggle(editor, isSelected, visibility, isEditable);
  }

  destroyPopup() {
    this.#popup.destroy();
  }

  updatePopupColor(editor: Annotation) {
    this.#popup.updateColor(editor);
  }

  /** Opens the box to write a comment, by the annotation. */
  async showDialog(uiManager: UIManager | null, editor: Annotation, posX: number, posY: number, options?: { height?: number }) {
    if (this.#editing) this.#finish();
    // The comment's popup, if shown, would cover the box.
    this.#popup.destroy();
    const { contentsObj, color } = editor.getData();
    this.#editing = { editor, uiManager };
    // While typing, keys such as Delete and the arrows are not shortcuts for the annotations.
    uiManager?.removeEditListeners();
    this.#onDialog({
      x: posX,
      y: posY,
      text: contentsObj?.str || "",
      color: color ? this.#lib.Util.makeHexColor(color[0], color[1], color[2]) : null,
      height: options?.height,
    });
  }

  /** The box's Save: the annotation takes the text (an empty one removes the comment). */
  save(text: string) {
    const editing = this.#editing;
    if (!editing) return;
    editing.editor.comment = text.trim() ? text : null;
    this.#finish();
  }

  /** The box's Cancel. */
  cancel() {
    this.#finish();
  }

  #finish() {
    const editing = this.#editing;
    this.#editing = null;
    this.#onDialog(null);
    if (!editing) return;
    editing.editor.focusCommentButton?.();
    editing.uiManager?.addEditListeners();
  }

  /** The annotation's color, made light or dark enough to read the comment on. PDF.js measures
   *  the text color once; Billy's changes with the theme, so it is measured each time. */
  makeCommentColor(color: number[] | null, opacity?: number): string | null {
    if (!color) return null;
    const lib = this.#lib;
    const probe = document.createElement("span");
    probe.style.color = "var(--fg)";
    probe.style.display = "none";
    document.body.append(probe);
    const fg = lib.getRGB(getComputedStyle(probe).color);
    probe.remove();
    return lib.findContrastColor(lib.applyOpacity(color, opacity ?? 1), fg);
  }

  destroy() {
    this.#finish();
    this.#popup.destroy();
  }
}

/** The comment shown by an annotation: its date and text, with Edit and Delete when it can be
 *  changed. Ported from Firefox's CommentPopup (web/comment_manager.js). */
class CommentPopup {
  #lib: Lib;
  #manager: CommentManager;
  #dateFormat = new Intl.DateTimeFormat(undefined, { dateStyle: "long" });
  #container: HTMLDivElement | null = null;
  #buttons: HTMLDivElement | null = null;
  #text: HTMLDivElement | null = null;
  #time: HTMLTimeElement | null = null;
  #editor: Annotation = null;
  #selected = false;
  #visible = false;
  #posX = 0;
  #posY = 0;
  #width = 0;
  #previousFocus: Element | null = null;
  /** Ends the watch for clicks outside the popup. */
  #clickAway: AbortController | null = null;

  constructor(lib: Lib, manager: CommentManager) {
    this.#lib = lib;
    this.#manager = manager;
  }

  #create(): HTMLDivElement {
    if (this.#container) return this.#container;
    const container = (this.#container = document.createElement("div"));
    container.className = "commentPopup";
    container.id = "commentPopup";
    container.tabIndex = -1;
    container.role = "dialog";
    container.ariaModal = "false";
    container.ariaLabel = "Comment";
    container.addEventListener("contextmenu", (e) => e.preventDefault());
    container.addEventListener("keydown", (e) => {
      if (e.key === "Escape") {
        this.toggle(this.#editor, true, false);
        (this.#previousFocus as HTMLElement | null)?.focus();
        e.preventDefault();
        e.stopPropagation();
      }
    });
    container.addEventListener("click", () => container.focus());

    const top = document.createElement("div");
    top.className = "commentPopupTop";
    const time = (this.#time = document.createElement("time"));
    time.className = "commentPopupTime";

    const buttons = (this.#buttons = document.createElement("div"));
    buttons.className = "commentPopupButtons";
    const edit = document.createElement("button");
    edit.classList.add("commentPopupEdit", "toolbarButton");
    edit.title = edit.ariaLabel = "Edit comment";
    edit.ariaHasPopup = "dialog";
    edit.addEventListener("click", (e) => {
      // Not on to the popup, which would take the focus back from the box.
      e.stopPropagation();
      const editor = this.#editor;
      const height = this.#text ? parseFloat(getComputedStyle(this.#text).height) : undefined;
      this.toggle(editor, true, false);
      editor.editComment({ height });
    });
    const del = document.createElement("button");
    del.classList.add("commentPopupDelete", "toolbarButton");
    del.title = del.ariaLabel = "Delete comment";
    del.addEventListener("click", (e) => {
      e.stopPropagation();
      const editor = this.#editor;
      const saved = editor.comment;
      this.destroy();
      // With undo, as in Firefox.
      if (saved?.text) editor._uiManager.deleteComment(editor, saved);
      else editor.comment = null;
      editor.focus();
    });
    for (const b of [edit, del]) {
      b.tabIndex = 0;
      b.addEventListener("contextmenu", (e) => e.preventDefault());
    }
    buttons.append(edit, del);
    top.append(time, buttons);

    const text = (this.#text = document.createElement("div"));
    text.className = "commentPopupText";
    container.append(top, document.createElement("hr"), text);
    return container;
  }

  /** The popup's width, measured once. */
  #popupWidth(): number {
    if (this.#width) return this.#width;
    const container = this.#create();
    const { style } = container;
    style.opacity = "0";
    style.display = "block";
    document.body.append(container);
    this.#width = container.getBoundingClientRect().width;
    container.remove();
    style.opacity = style.display = "";
    return this.#width;
  }

  updateColor(editor: Annotation) {
    if (this.#editor !== editor || !this.#visible || !this.#container) return;
    const { color, opacity } = editor.getData();
    this.#container.style.backgroundColor = this.#manager.makeCommentColor(color, opacity) || "";
  }

  #hide(editor?: Annotation) {
    this.#clickAway?.abort();
    this.#clickAway = null;
    const container = this.#create();
    container.classList.add("hidden");
    container.classList.remove("selected");
    (editor || this.#editor)?.setCommentButtonStates({ selected: false, hasPopup: false });
    this.#editor = null;
    this.#selected = false;
    this.#visible = false;
    this.#text?.replaceChildren();
  }

  toggle(editor: Annotation, isSelected: boolean, visibility?: boolean, isEditable = true) {
    if (!editor) {
      this.destroy();
      return;
    }
    if (isSelected) {
      visibility ??= this.#editor === editor ? !this.#selected || !this.#visible : true;
    } else {
      if (this.#selected) return;
      visibility ??= !this.#visible;
    }
    if (!visibility) {
      this.#hide(editor);
      return;
    }

    this.#visible = true;
    // A click anywhere else closes it. (Clicks on a comment marker are left to the marker, which
    // opens or closes its own comment.)
    if (!this.#clickAway) {
      const watch = (this.#clickAway = new AbortController());
      document.addEventListener(
        "pointerdown",
        (e) => {
          const target = e.target as Element | null;
          if (target?.closest?.(".commentPopup, .annotationCommentButton, .comment-box")) return;
          this.#hide();
        },
        { capture: true, signal: watch.signal },
      );
    }
    if (this.#editor !== editor) this.#editor?.setCommentButtonStates({ selected: false, hasPopup: false });
    const container = this.#create();
    this.#buttons!.classList.toggle("hidden", !isEditable);
    container.classList.remove("hidden");
    container.classList.toggle("selected", isSelected);
    this.#selected = isSelected;
    this.#editor = editor;
    editor.setCommentButtonStates({ selected: isSelected, hasPopup: true });

    const { contentsObj, richText, creationDate, modificationDate, color, opacity } = editor.getData();
    container.style.backgroundColor = this.#manager.makeCommentColor(color, opacity) || "";
    const text = this.#text!;
    text.replaceChildren();
    const html = richText?.str && (!contentsObj?.str || richText.str === contentsObj.str) ? richText.html : contentsObj?.str;
    if (html) this.#lib.renderRichText({ html, dir: contentsObj?.dir || "auto", className: "richText" } as never, text);
    const date = this.#lib.PDFDateString.toDateObject(modificationDate || creationDate);
    this.#time!.textContent = date ? this.#dateFormat.format(date) : "";
    const [x, y] = editor.commentPopupPosition;
    this.#setPosition(x, y, editor.hasDefaultPopupPosition());
    editor.elementBeforePopup.after(container);
    container.addEventListener("focus", ({ relatedTarget }) => (this.#previousFocus = relatedTarget as Element | null), { once: true });
    if (isSelected) setTimeout(() => container.focus(), 0);
  }

  /** Places the popup, as a fraction of the page, kept on screen when it is at its default place. */
  #setPosition(x: number, y: number, correct: boolean) {
    if (!correct) {
      this.#editor.commentPopupPosition = [x, y];
    } else {
      const parent = this.#editor.parentBoundingClientRect;
      const widthRatio = this.#popupWidth() / parent.width;
      if (x + widthRatio > 1) x -= widthRatio - this.#editor.commentButtonWidth;
      x = Math.max(x, -parent.x / parent.width + 0.01);
    }
    this.#posX = x;
    this.#posY = y;
    const { style } = this.#container!;
    style.left = `${100 * this.#posX}%`;
    style.top = `${100 * this.#posY}%`;
  }

  destroy() {
    this.#hide();
    this.#container?.remove();
    this.#container = this.#text = this.#time = this.#buttons = null;
    this.#posX = this.#posY = 0;
    this.#width = 0;
    this.#previousFocus = null;
  }
}
