#!/usr/bin/env node
// Split content/learning.json into small on-demand chunks for web/dist/content/.
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const src = resolve(root, "content/learning.json");
const outDir = process.argv[2] ? resolve(process.argv[2]) : resolve(root, "web/dist/content");

const data = JSON.parse(readFileSync(src, "utf8"));

mkdirSync(resolve(outDir, "glossary"), { recursive: true });
mkdirSync(resolve(outDir, "quiz"), { recursive: true });

writeFileSync(resolve(outDir, "learning.json"), JSON.stringify(data));
writeFileSync(resolve(outDir, "glossary/refs.json"), JSON.stringify(data.references || {}));
for (const cat of ["ansi", "electrical", "industrial"]) {
  writeFileSync(resolve(outDir, `glossary/${cat}.json`), JSON.stringify(data[cat] || []));
}
for (const [lessonId, questions] of Object.entries(data.quiz || {})) {
  writeFileSync(resolve(outDir, `quiz/${lessonId}.json`), JSON.stringify(questions));
}

console.log(`==> Split content/learning.json into ${outDir}/glossary/* and ${outDir}/quiz/* (${Object.keys(data.quiz || {}).length} quiz files)`);
