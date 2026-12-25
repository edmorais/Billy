// Draws Billy's icons: a letter B made of nine stacked books.
//
//   src-tauri/icons/icon-source.svg  the app icon: the B on a rounded "Dusk" tile (violet to
//                                    wine) that fills the icon
//   src-tauri/icons/*                the icon files made from it, with the Tauri CLI
//   static/billy-mark.svg            the mark used inside the app: just the nine books
//   static/billy-mark-small.svg      the same for the title bar, in plain bars
//   static/favicon.png
//
// Up to 64 px, the icon is drawn again for each size instead of shrunk: every book is a whole
// number of pixels high, and the smallest sizes have fewer books. Shrinking the big drawing would blur
// the books into each other.
//
// Usage: node scripts/make-icons.mjs

import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const icons = join(root, "src-tauri", "icons");

// The books, top to bottom: their colours and how far each one reaches, as a part of the B's
// width. The middle book is the shortest, making the B's waist.
const ROSE = "#e0607e";
const AMBER = "#f0b44c";
const TEAL = "#5fc0b5";
const VIOLET = "#b48ae8";
const CREAM = "#f6efe2";
const COLORS = [ROSE, AMBER, TEAL, VIOLET, CREAM, ROSE, AMBER, TEAL, VIOLET];
const REACH = [0.76, 0.87, 0.92, 0.84, 0.6, 0.9, 1, 1, 0.87];
// These books show their pages; the others show their spines.
const PAGES_ROWS = [1, 4, 7];
const PAGES = "#f7f1e3";
const PAGE_LINE = "#dccfb2";

// The full drawing, on a 512 grid. The books are 40 high and 4 apart, so they land on whole pixels
// at 512, 256 and 128 too.
const FULL = { left: 106, top: 60, width: 300, height: 40, gap: 4 };

// The small sizes, in pixels. `rows` are the books kept and `heights` how high each one is, or all of
// them. The books touch, so the B holds together: `shade` darkens each one's lowest pixels to tell it
// from the next, and `bands` draws the spines' bands and the pages.
const ALL = [0, 1, 2, 3, 4, 5, 6, 7, 8];
const SMALL = {
  16: { rows: [0, 2, 4, 6, 8], left: 3, top: 2, width: 10, heights: [3, 2, 2, 2, 3] },
  20: { rows: [0, 1, 3, 4, 6, 7, 8], left: 4, top: 3, width: 12, heights: 2 },
  24: { rows: ALL, left: 5, top: 3, width: 14, heights: 2 },
  32: { rows: ALL, left: 6, top: 3, width: 20, heights: 3, shade: 1 },
  40: { rows: ALL, left: 9, top: 6, width: 22, heights: 3, shade: 1 },
  48: { rows: ALL, left: 10, top: 6, width: 28, heights: 4, shade: 1, bands: true },
  64: { rows: ALL, left: 13, top: 9, width: 38, heights: 5, shade: 1, bands: true },
};
const ICO_SIZES = [16, 20, 24, 32, 40, 48, 64, 256];

/** A darker shade of a colour, for the bands on spines. */
function darker(hex, amount = 0.24) {
  const n = parseInt(hex.slice(1), 16);
  const c = [(n >> 16) & 255, (n >> 8) & 255, n & 255].map((v) => Math.round(v * (1 - amount)));
  return `#${c.map((v) => v.toString(16).padStart(2, "0")).join("")}`;
}

const rect = (x, y, w, h, fill, more = "") => `<rect x="${x}" y="${y}" width="${w}" height="${h}" fill="${fill}"${more}/>`;

/** The nine books in full. `outline` adds a faint edge, so cream books show on light backgrounds. */
function books({ outline = false } = {}) {
  const { left, top, width, height: h, gap } = FULL;
  const edge = outline ? ` stroke="#000000" stroke-opacity="0.2" stroke-width="6"` : "";
  return REACH.map((reach, r) => {
    const y = top + r * (h + gap);
    const w = Math.round((width * reach) / 2) * 2;
    const fill = COLORS[r];
    const band = darker(fill);
    let s = rect(left, y, w, h, fill, ` rx="3"${edge}`);
    if (PAGES_ROWS.includes(r)) {
      s += rect(left + 8, y + 6, w - 16, h - 12, PAGES, ` rx="1"`);
      for (const dy of [14, 22]) s += rect(left + 14, y + dy, w - 28, 4, PAGE_LINE);
    } else {
      s += rect(left + 14, y, 8, h, band);
      s += rect(left + w - 22, y, 8, h, band);
      if (w > 200) s += rect(left + Math.round(w * 0.19) * 2, y + h / 2 - 4, Math.round(w * 0.13) * 2, 8, band, ` rx="1"`);
    }
    // Light along the top edge and shade along the bottom one, so each book has some thickness.
    s += rect(left + 1, y, w - 2, 3, "#ffffff", ` fill-opacity="0.28"`);
    s += rect(left + 1, y + h - 4, w - 2, 4, "#000000", ` fill-opacity="0.12"`);
    return s;
  }).join("");
}

/** The books for a small size: plain bars on whole pixels. */
function smallBooks({ rows, left, top, width, heights, shade = 0, bands = false }) {
  let y = top;
  return rows
    .map((r, i) => {
      const h = Array.isArray(heights) ? heights[i] : heights;
      const w = Math.round(width * REACH[r]);
      const band = darker(COLORS[r]);
      let s = rect(left, y, w, h, COLORS[r]);
      if (bands && COLORS[r] !== CREAM) {
        if (PAGES_ROWS.includes(r)) s += rect(left + 1, y + 1, w - 2, h - shade - 1, PAGES);
        else s += rect(left + 2, y, 1, h, band) + rect(left + w - 3, y, 1, h, band);
      }
      if (shade) s += rect(left, y + h - shade, w, shade, darker(COLORS[r], 0.42));
      y += h;
      return s;
    })
    .join("");
}

const DUSK = `<linearGradient id="dusk" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="#35276f"/>
      <stop offset="1" stop-color="#521736"/>
    </linearGradient>`;

const RIM = `<linearGradient id="rim" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#ffffff" stop-opacity="0.38"/>
      <stop offset="0.4" stop-color="#ffffff" stop-opacity="0.06"/>
      <stop offset="0.6" stop-color="#000000" stop-opacity="0.06"/>
      <stop offset="1" stop-color="#000000" stop-opacity="0.38"/>
    </linearGradient>`;

// The tile fills the whole canvas, with no margin; only its rounded corners are transparent.
function appIcon() {
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512">
  <!-- Generated by scripts/make-icons.mjs. -->
  <defs>
    ${DUSK}
    ${RIM}
    <filter id="shadow" x="-20%" y="-20%" width="140%" height="140%">
      <feDropShadow dx="0" dy="8" stdDeviation="10" flood-color="#0d0618" flood-opacity="0.55"/>
    </filter>
  </defs>
  <rect width="512" height="512" rx="88" fill="url(#dusk)"/>
  <g filter="url(#shadow)">${books()}</g>
  <rect x="2.5" y="2.5" width="507" height="507" rx="85.5" fill="none" stroke="url(#rim)" stroke-width="5"/>
</svg>
`;
}

function smallIcon(size) {
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${size} ${size}">
  <defs>
    ${DUSK}
    ${RIM}
  </defs>
  <rect width="${size}" height="${size}" rx="${(size * 88) / 512}" fill="url(#dusk)"/>
  ${smallBooks(SMALL[size])}
  <rect x="0.5" y="0.5" width="${size - 1}" height="${size - 1}" rx="${(size * 88) / 512 - 0.5}" fill="none" stroke="url(#rim)" stroke-opacity="0.7"/>
</svg>
`;
}

// Inside the app: only the books, on a transparent background, cropped to the B.
function mark() {
  const pad = 4;
  const { left, top, width, height, gap } = FULL;
  const box = [left - pad, top - pad, width + 2 * pad, REACH.length * (height + gap) - gap + 2 * pad];
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${box.join(" ")}">
  <!-- Generated by scripts/make-icons.mjs. -->
  ${books({ outline: true })}
</svg>
`;
}

// For the title bar, at 14 by 18: the books of the 24 px icon. The cream book is darker here, as it
// has no dark tile behind it and would vanish on a light title bar.
function smallMark() {
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 14 18">
  <!-- Generated by scripts/make-icons.mjs. -->
  ${smallBooks({ ...SMALL[24], left: 0, top: 0 }).replace(CREAM, "#d3c29b")}
</svg>
`;
}

/** An .ico file with these PNGs, one for each size. */
function ico(pngs) {
  const head = Buffer.alloc(6 + 16 * pngs.length);
  head.writeUInt16LE(1, 2);
  head.writeUInt16LE(pngs.length, 4);
  let offset = head.length;
  pngs.forEach(({ size, data }, i) => {
    const at = 6 + 16 * i;
    head.writeUInt8(size % 256, at);
    head.writeUInt8(size % 256, at + 1);
    head.writeUInt16LE(1, at + 4);
    head.writeUInt16LE(32, at + 6);
    head.writeUInt32LE(data.length, at + 8);
    head.writeUInt32LE(offset, at + 12);
    offset += data.length;
  });
  return Buffer.concat([head, ...pngs.map((p) => p.data)]);
}

const work = mkdtempSync(join(tmpdir(), "billy-icons-"));
const tauriIcon = (svg, ...args) =>
  execFileSync(process.execPath, [join(root, "node_modules", "@tauri-apps", "cli", "tauri.js"), "icon", svg, ...args], {
    cwd: root,
    stdio: ["ignore", "ignore", "pipe"],
  });

try {
  const source = join(icons, "icon-source.svg");
  writeFileSync(source, appIcon());
  writeFileSync(join(root, "static", "billy-mark.svg"), mark());
  writeFileSync(join(root, "static", "billy-mark-small.svg"), smallMark());

  // Every file from the full drawing first, then the small sizes drawn for themselves.
  tauriIcon(source);
  for (const extra of ["android", "ios"]) rmSync(join(icons, extra), { recursive: true, force: true });

  const png = (size) => join(work, String(size), `${size}x${size}.png`);
  for (const size of ICO_SIZES) {
    const svg = join(work, `${size}.svg`);
    writeFileSync(svg, SMALL[size] ? smallIcon(size) : appIcon());
    mkdirSync(join(work, String(size)));
    tauriIcon(svg, "--png", String(size), "--output", join(work, String(size)));
  }
  writeFileSync(join(icons, "icon.ico"), ico(ICO_SIZES.map((size) => ({ size, data: readFileSync(png(size)) }))));
  copyFileSync(png(32), join(icons, "32x32.png"));
  copyFileSync(png(64), join(icons, "64x64.png"));
  copyFileSync(png(32), join(root, "static", "favicon.png"));
} finally {
  rmSync(work, { recursive: true, force: true });
}
console.log("wrote src-tauri/icons, static/billy-mark.svg, static/billy-mark-small.svg and static/favicon.png");
