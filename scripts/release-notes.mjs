// Prints a release's notes from CHANGELOG.md, followed by how to install. The release workflow
// uses it for the GitHub release's text, which Billy's update banner shows the first line of.
// Usage: node scripts/release-notes.mjs <version>   (for example 1.3.1, with or without a "v")
// Fails when CHANGELOG.md has no section for the version, so no release goes out without notes.

import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const version = (process.argv[2] ?? "").replace(/^v/, "");
if (!version) {
  console.error("Usage: node scripts/release-notes.mjs <version>");
  process.exit(2);
}

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const lines = readFileSync(join(root, "CHANGELOG.md"), "utf8").split(/\r?\n/);
const start = lines.findIndex((line) => line === `## ${version}` || line.startsWith(`## ${version} `));
if (start < 0) {
  console.error(`CHANGELOG.md has no section for ${version}. Add "## ${version} (date)" with its notes.`);
  process.exit(1);
}
let end = lines.findIndex((line, i) => i > start && line.startsWith("## "));
if (end < 0) end = lines.length;
const notes = lines.slice(start + 1, end).join("\n").trim();
if (!notes) {
  console.error(`The section for ${version} in CHANGELOG.md is empty.`);
  process.exit(1);
}

console.log(`${notes}

---

Download \`Billy_${version}_x64-setup.exe\` below and run it. Billy installs for your user account only. If you already have Billy, it offers this update by itself.`);
