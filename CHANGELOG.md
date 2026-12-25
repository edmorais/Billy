# What's new in Billy

Each release starts with a one-line summary. Billy's update banner shows that line, and the release page on GitHub shows the whole section.

## 1.5.2 (25 December 2026)

Billy's icon is sharper, above all in the taskbar and the title bar.

**Changed**

- **A refined icon.** It is still a B made of nine stacked books, in the same colors. The B is easier to read, the edge around the tile is thinner, and the books have some depth.
- **Sharp at small sizes.** The small icons are now drawn for their size instead of shrunk from the big one, so the books no longer blur together. Windows may show the old icon for a while after you update.

## 1.5.1 (12 December 2026)

The outline follows your reading, and you can make the reader's side panels wider.

**New**

- **The outline follows your reading.** As you scroll or turn pages, the outline marks the entry for the page you're on and keeps it in view. The section it is in opens by itself, and closes again when you read past it. Sections you open or close yourself stay as you left them.
- **Wider side panels.** Drag the inner edge of the Pages and Outline panel or the Notes panel to make it wider or narrower. Double-click the edge for the usual width. Billy remembers the widths. Page thumbnails grow with the panel.

**Changed**

- The Pages and Outline panel has square corners, like the rest of the reader.

## 1.5.0 (11 December 2026)

You can comment on your highlights in PDFs, right from the highlight.

**New**

- **Comments on highlights.** Click a highlight and its pop-up has an **Add comment** button. Write your comment and press Ctrl+Enter, or **Add**. A small marker by the highlight shows that it has a comment: click it to read the comment, edit it or delete it. Click anywhere else to close it.
- **Comments are saved in the PDF.** When you save, comments go into the file as the highlight's note, so other PDF readers show them too. Comments that are already in a PDF show the same way.
- **Comments in the Notes panel.** The Notes panel shows each comment under its highlight, also before you save.

**Changed**

- Go to the previous or next PDF in the folder with **Ctrl+Shift+Left** and **Ctrl+Shift+Right**. Ctrl+Left and Ctrl+Right again move a selected annotation, as PDF.js intends.

**Fixed**

- The **Highlight** and **Comment** buttons that appear over selected text now work with the Select tool on. Before, they cleared the selection and did nothing.
- The pop-up on a selected highlight now shows its icons. The Remove highlight button looked empty before.

## 1.4.0 (3 December 2026)

In the reader, you can go to the previous or next PDF in the same folder.

- Use the ‹ › buttons next to Back, or press Ctrl+Left and Ctrl+Right. Hover over a button to see which file it opens.
- The files come in the order the library view is sorted. Subfolders, missing files and files on disconnected drives are skipped.
- If you have unsaved annotations, Billy asks first, as when you go back to the library.
- In the page number box and the find bar, Ctrl+Left and Ctrl+Right still move by words.
- Billy now remembers the page you were on even when you leave a document right after turning the page.

## 1.3.2 (3 December 2026)

You can pick the highlight and drawing colors before you highlight or draw, and presenting shows a red laser pointer.

- A new color no longer repaints the strokes you have already drawn. It applies to the next ones.
- A color picked just after a highlight changes that highlight and the next ones, as in Expedite. Picking again changes only the next ones.
- Thickness, opacity and text size are also kept for the next annotations.
- While presenting with the Select tool, the pointer is a red laser dot that stays when the mouse rests.

## 1.3.1 (1 December 2026)

The reader no longer shows the Image tool, which did nothing.

- Images that are already in a PDF still show on the page and in Notes.

## 1.3.0 (1 December 2026)

You can rename a document or move it to the Recycle Bin from its right-click menu.

- **Rename…** keeps the ".pdf" ending and never replaces another file. The document keeps its favorite, read status, annotations and place in the history.
- **Move to Recycle Bin…** asks first. You can restore the file from the Recycle Bin. Billy forgets the document in every library, so a restored file comes back without its favorite, read status or annotations.
- These are the only times Billy changes a file in your folders, apart from **Save to original file** in the reader. Each one asks first.

## 1.2.0 (1 December 2026)

A new reader, the same as Expedite's, with one toolbar, a sidebar for pages and the outline, and a Notes panel.

- **One toolbar** for pages, zoom, page layout (scrolling and spreads), presenting, rotating, the annotation tools, printing, notes and find.
- **Sidebar** with page thumbnails and the document's outline.
- **Notes** lists the annotations in the PDF, including the ones you just added. Click one to go to it.
- **Tool options:** colors for the highlighter, text and pen, the text size, and the pen's thickness and opacity. Billy remembers them. With an annotation selected, they change that annotation.
- **Present** (Ctrl+L) shows the document full screen, one page at a time on black. Click, or use the arrow keys, to turn pages. Escape stops.
- **Find** has match case and whole words, and counts the matches.
- The sidebar and Notes panel open as you left them.
- After you save annotations, the document reopens at the same place, so later changes build on what you saved.
- Some things from the old reader are gone: the signature tool, document properties, and the attachments and layers panels.

## 1.1.1 (25 November 2026)

The sidebar lists Libraries, Folders and History, in that order, and scrolls as one.

- History sits at the bottom of the sidebar when there is room.
- When the sections don't fit, they scroll together, with no separate scroll bar for the folders.
- Click the History heading to collapse or expand it. Billy remembers which.

## 1.1.0 (24 November 2026)

A history of the documents you open, and six more color themes.

- **History** in the sidebar shows the last five documents you opened, in any library. The arrow next to it opens the History view.
- **The History view** lists up to 100 documents, newest first, and can show one library only.
- **Settings → History:** turn the history on or off, choose how many documents the view lists, or clear it.
- **Six new color themes:** Dusk, Ember, Saffron, Olive, Indigo and Midnight.
- Favorites and read status set from the history go to the document's own library.
- More space between the sidebar's sections.

## 1.0.3 (23 November 2026)

Documents open at Page fit, and Settings has a Reader section.

- **Settings → Reader:** choose how documents open: the zoom (Automatic, Page fit or Actual size), the scrolling and the spreads.
- Billy still opens each document at the page you were reading.

## 1.0.2 (23 November 2026)

Billy opens as you left it.

- The window comes back at the same size and place, and maximized if it was.
- Billy opens the library you were in, with its view, its open folder and its expanded folders.
- A change to the view is saved at once, so it is kept even if you close Billy right after.

## 1.0.1 (22 November 2026)

Clearer settings, with their sections listed on the left.

- **Settings** has Appearance, Updates and About. **Library settings** has General, Folders, Ignored folders and, when there are any, Missing files.
- While a dialog is open, you can still move, maximize, minimize and close the window.
- About says who made Billy.

## 1.0.0-rc.2 (22 November 2026)

Covers that went missing are made again by themselves.

- At startup, Billy makes again any cover whose image is gone. A cover that fails to load is made again too.
- **Library settings → Rebuild covers** makes all of a library's covers again.
- Cleaning up now deletes only the covers of documents Billy has just forgotten.

## 1.0.0-rc (22 November 2026)

A new, full-size app icon, and less left behind when you delete a library.

- Deleting a library, or removing a folder from it, also forgets the documents no library uses any more, and their covers.

## 0.9.6 (22 November 2026)

Syncing a big folder works in one go, and you can leave subfolders out.

- A sync no longer stops with "database is locked" after about 200 PDFs.
- **Ignore a subfolder:** right-click it and choose **Ignore this folder**. Library settings lists the ignored folders, to bring them back.

## 0.9.5 (21 November 2026)

The first release of Billy.

- Libraries of folders, with real covers, favorites and read status.
- Several grid and list views, sorting, search, and the documents in subfolders.
- A reader with annotations, saved in Billy's own copy, or into the file if you choose.
- Syncing by hand or automatically, light and dark mode, color and type themes, and updates.
