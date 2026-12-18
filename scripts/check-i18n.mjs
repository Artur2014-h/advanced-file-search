import fs from "node:fs";
import path from "node:path";

const root = path.resolve(process.cwd());
const enPath = path.join(root, "src", "i18n", "en.ts");
const ruPath = path.join(root, "src", "i18n", "ru.ts");

function keys(file) {
  const text = fs.readFileSync(file, "utf8");
  return [...text.matchAll(/^\s*"([^"]+)"\s*:/gm)].map(m => m[1]);
}

const enKeys = new Set(keys(enPath));
const ruKeys = new Set(keys(ruPath));
const missingRu = [...enKeys].filter(k => !ruKeys.has(k));
const missingEn = [...ruKeys].filter(k => !enKeys.has(k));

let failed = false;
if (missingRu.length) {
  console.error("Missing keys in ru.ts:", missingRu.join(", "));
  failed = true;
}
if (missingEn.length) {
  console.error("Missing keys in en.ts:", missingEn.join(", "));
  failed = true;
}

// Catch common UTF-8 double-encoding / mojibake markers in source files.
const mojibake = /(в[ЂЃЌЋЏђѓќћџ°±²³´µ¶·№є»јЅѕї‚‹›]|Р[ЃЌЋЏђѓќћџ°±²³´µ¶·ё№є»јЅѕї‚‹›]|С[ЃЌЋЏђѓќћџ°±²³´µ¶·№є»јЅѕї‚‹›]|Ð|Ñ|вЂ)/;
const scanDirs = ["src", "src-tauri/src", "docs"];
const scanRootFiles = ["README.md", "PROGRESS.md", "PROJECT_CONTEXT.md", "AGENTS.md", "CHANGELOG.md"];
const offenders = [];

function scanFile(full) {
  const lines = fs.readFileSync(full, "utf8").split(/\r?\n/);
  lines.forEach((line, i) => {
    if (mojibake.test(line)) offenders.push(`${path.relative(root, full)}:${i + 1}: ${line.trim()}`);
  });
}

function walk(dir) {
  if (!fs.existsSync(dir)) return;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      walk(full);
    } else if (/\.(tsx?|rs|md|json|css|html)$/.test(entry.name)) {
      scanFile(full);
    }
  }
}

for (const d of scanDirs) walk(path.join(root, d));
for (const f of scanRootFiles) {
  const full = path.join(root, f);
  if (fs.existsSync(full)) scanFile(full);
}

if (offenders.length) {
  console.error("Possible mojibake found:\n" + offenders.join("\n"));
  failed = true;
}

if (failed) process.exit(1);
console.log(`i18n check OK (${enKeys.size} EN keys, ${ruKeys.size} RU keys, no mojibake markers found).`);
