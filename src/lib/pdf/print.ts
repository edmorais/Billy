// Printing a PDF, as PDF.js does in Firefox: each page is drawn at print resolution (with the
// document's annotations, saved or not), the pages are put in a container that only shows when
// printing, and the system's print dialog does the rest.

import type { PDFDocumentProxy } from "./pdfjs";

/** Print resolution, in dots per inch (PDF.js's own). */
const DPI = 150;

export interface PrintProgress {
  done: number;
  total: number;
}

/**
 * Prints the document. `onProgress` follows the drawing of the pages; `cancelled` is checked
 * between pages. Resolves once the print dialog has closed (or printing was cancelled).
 */
export async function printPdf(
  doc: PDFDocumentProxy,
  annotationMode: number,
  onProgress: (p: PrintProgress) => void,
  cancelled: () => boolean,
): Promise<void> {
  const total = doc.numPages;
  const storage = (doc.annotationStorage as unknown as { print: unknown }).print;
  const first = (await doc.getPage(1)).getViewport({ scale: 1 });
  const urls: string[] = new Array(total);
  const pool = new EncoderPool();
  let done = 0;
  const encoding: Promise<void>[] = [];
  const inFlight = new Set<Promise<void>>();
  try {
    for (let n = 1; n <= total; n++) {
      if (cancelled()) return;
      const page = await doc.getPage(n);
      const viewport = page.getViewport({ scale: DPI / 72 });
      const canvas = document.createElement("canvas");
      canvas.width = Math.floor(viewport.width);
      canvas.height = Math.floor(viewport.height);
      const ctx = canvas.getContext("2d");
      if (ctx) {
        ctx.fillStyle = "#ffffff";
        ctx.fillRect(0, 0, canvas.width, canvas.height);
      }
      await page.render({
        canvas,
        viewport,
        intent: "print",
        annotationMode,
        printAnnotationStorage: storage as never,
      }).promise;
      page.cleanup();
      // Encoding is the slow part; workers do it while the next pages draw.
      const bitmap = await createImageBitmap(canvas);
      canvas.width = canvas.height = 0;
      const index = n - 1;
      const job: Promise<void> = pool.encode(bitmap).then((blob) => {
        urls[index] = URL.createObjectURL(blob);
        onProgress({ done: ++done, total });
        inFlight.delete(job);
      });
      inFlight.add(job);
      encoding.push(job);
      // Keep only a few pages waiting, so memory stays small for long documents.
      while (inFlight.size > pool.size * 2) await Promise.race(inFlight);
    }
    await Promise.all(encoding);
    if (cancelled()) return;
    await printImages(urls, first.width, first.height);
  } finally {
    pool.close();
    for (const url of urls) if (url) URL.revokeObjectURL(url);
  }
}

/** A few workers that encode page bitmaps as PNG. */
class EncoderPool {
  readonly size = Math.max(2, Math.min(6, (navigator.hardwareConcurrency || 4) - 1));
  #workers: Worker[] = [];
  #next = 0;
  #id = 0;
  #waiting = new Map<number, { resolve: (b: Blob) => void; reject: (e: Error) => void }>();

  constructor() {
    for (let i = 0; i < this.size; i++) {
      const w = new Worker(new URL("./encode.worker.ts", import.meta.url), { type: "module" });
      w.onmessage = (e: MessageEvent<{ id: number; blob?: Blob; error?: string }>) => {
        const job = this.#waiting.get(e.data.id);
        this.#waiting.delete(e.data.id);
        if (e.data.blob) job?.resolve(e.data.blob);
        else job?.reject(new Error(e.data.error ?? "Could not prepare a page"));
      };
      this.#workers.push(w);
    }
  }

  encode(bitmap: ImageBitmap): Promise<Blob> {
    const id = ++this.#id;
    const worker = this.#workers[this.#next++ % this.#workers.length];
    return new Promise((resolve, reject) => {
      this.#waiting.set(id, { resolve, reject });
      worker.postMessage({ id, bitmap }, [bitmap]);
    });
  }

  close() {
    for (const w of this.#workers) w.terminate();
  }
}

/** Puts the page images in a container shown only for printing, and opens the print dialog. */
async function printImages(urls: string[], widthPt: number, heightPt: number) {
  const holder = document.createElement("div");
  holder.id = "print-pages";
  const style = document.createElement("style");
  style.textContent = `
    @page { size: ${widthPt}pt ${heightPt}pt; margin: 0; }
    @media screen { #print-pages { display: none; } }
    @media print {
      html, body { height: auto !important; overflow: visible !important; background: #fff !important; }
      body > *:not(#print-pages) { display: none !important; }
      #print-pages { display: block; }
      #print-pages img { display: block; width: 100%; height: auto; break-after: page; }
      #print-pages img:last-child { break-after: auto; }
    }`;
  holder.append(style);
  for (const url of urls) {
    const img = document.createElement("img");
    img.src = url;
    holder.append(img);
  }
  document.body.append(holder);
  try {
    await Promise.all([...holder.querySelectorAll("img")].map((img) => img.decode().catch(() => {})));
    const after = new Promise<void>((resolve) => window.addEventListener("afterprint", () => resolve(), { once: true }));
    window.print();
    // The dialog may close before or after print() returns; wait for afterprint, but not forever.
    await Promise.race([after, new Promise((r) => setTimeout(r, 1500))]);
  } finally {
    holder.remove();
  }
}
