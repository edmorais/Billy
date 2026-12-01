// Copies the data files PDF.js loads at run time (character maps, standard fonts, WebAssembly
// decoders, color profiles and annotation icons) from node_modules/pdfjs-dist into
// static/pdfjs, where the app serves them. Runs before `npm run dev` and `npm run build`, so
// they always match the installed pdfjs-dist version.

import { cpSync, existsSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const src = join(root, "node_modules", "pdfjs-dist");
const dest = join(root, "static", "pdfjs");
const version = JSON.parse(readFileSync(join(src, "package.json"), "utf8")).version;
const stamp = join(dest, "VERSION");

if (existsSync(stamp) && readFileSync(stamp, "utf8") === version) process.exit(0);

rmSync(dest, { recursive: true, force: true });
for (const [from, to] of [
  ["cmaps", "cmaps"],
  ["standard_fonts", "standard_fonts"],
  ["wasm", "wasm"],
  ["iccs", "iccs"],
  ["web/images", "images"],
]) {
  cpSync(join(src, from), join(dest, to), { recursive: true });
}
cpSync(join(src, "LICENSE"), join(root, "src-tauri", "licenses", "pdfjs-LICENSE.txt"));
writeFileSync(stamp, version);
console.log(`Copied PDF.js ${version} data files to static/pdfjs`);
