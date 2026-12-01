// Loads PDF.js on first use, so Billy starts without it, and opens PDFs through a range
// transport: PDF.js asks for the parts of the file it needs, and Billy's backend reads only
// those from disk. Nothing is served over a URL.

type Lib = typeof import("pdfjs-dist");
type Viewer = typeof import("pdfjs-dist/web/pdf_viewer.mjs");
export type PDFDocumentProxy = import("pdfjs-dist").PDFDocumentProxy;
export type PDFDocumentLoadingTask = import("pdfjs-dist").PDFDocumentLoadingTask;

export interface Pdfjs {
  lib: Lib;
  viewer: Viewer;
}

/** A PDF to open: its size, and a way to read a range of its bytes. */
export interface PdfSource {
  size: number;
  /** Reads bytes `begin` up to (not including) `end`. */
  read: (begin: number, end: number) => Promise<Uint8Array>;
}

let loading: Promise<Pdfjs> | null = null;

/** PDF.js and its viewer components. Loads them once; every document shares the one worker. */
export function loadPdfjs(): Promise<Pdfjs> {
  loading ??= (async () => {
    const [lib, worker] = await Promise.all([import("pdfjs-dist"), import("pdfjs-dist/build/pdf.worker.min.mjs?url")]);
    lib.GlobalWorkerOptions.workerSrc = worker.default;
    // The viewer components look for the core library here.
    (globalThis as unknown as { pdfjsLib: Lib }).pdfjsLib = lib;
    const [viewer] = await Promise.all([import("pdfjs-dist/web/pdf_viewer.mjs"), import("pdfjs-dist/web/pdf_viewer.css")]);
    return { lib, viewer };
  })();
  loading.catch(() => (loading = null));
  return loading;
}

/** Files up to this size are read whole in one go: one read is quicker than several. */
const READ_WHOLE = 4 * 1024 * 1024;
/** Each range request asks for at least this much. */
const CHUNK = 256 * 1024;

/** Opens a PDF. Large files load by range, so they open as fast as small ones. */
export async function openPdf(source: PdfSource, onReadError: (err: unknown) => void): Promise<PDFDocumentLoadingTask> {
  const { lib } = await loadPdfjs();
  const common = {
    cMapUrl: "/pdfjs/cmaps/",
    cMapPacked: true,
    standardFontDataUrl: "/pdfjs/standard_fonts/",
    wasmUrl: "/pdfjs/wasm/",
    iccUrl: "/pdfjs/iccs/",
    isEvalSupported: false,
    enableXfa: true,
  };

  if (source.size <= READ_WHOLE) {
    return lib.getDocument({ ...common, data: await source.read(0, source.size) });
  }

  let task: PDFDocumentLoadingTask | null = null;
  class Transport extends lib.PDFDataRangeTransport {
    override requestDataRange(begin: number, end: number) {
      source.read(begin, end).then(
        (chunk) => this.onDataRange(begin, chunk),
        (err) => {
          onReadError(err);
          // PDF.js has no way to hear that a range failed; give up on the document instead.
          task?.destroy();
        },
      );
    }
  }
  const initial = await source.read(0, Math.min(source.size, CHUNK));
  task = lib.getDocument({
    ...common,
    range: new Transport(source.size, initial),
    rangeChunkSize: CHUNK,
    // Only what is needed to show the pages is read, rather than the whole book in the
    // background. Saving reads the rest when it needs it.
    disableAutoFetch: true,
    disableStream: true,
  });
  return task;
}
