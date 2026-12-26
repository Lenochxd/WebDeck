import { inspectMarkup } from '../../frontend/tools/markup.mjs';
import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';
import { spawnSync } from 'node:child_process';
const root = path.resolve(import.meta.dirname, '../..');
const require = createRequire(path.join(root, 'frontend/package.json'));
const { parse } = require('svelte/compiler');
const errors = [];
const { readCatalogs, localeDirectory } = await import('../i18n/catalog.mjs');
const { messages: english } = await readCatalogs();
const messages = new Map(Object.entries(english));
// TypeScript rejects duplicate properties too; report them here before generated JSON can hide them.
function inspectObjects(node, file) {
  if (!node || typeof node !== 'object') return;
  if (node.type === 'ObjectExpression') {
    const seen = new Set();
    for (const property of node.properties) {
      if (property.type !== 'Property' || property.computed) continue;
      const name = property.key.name ?? property.key.value;
      if (seen.has(name)) errors.push(`${file}: duplicate key ${name}`);
      seen.add(name);
    }
  }
  for (const value of Object.values(node)) {
    if (Array.isArray(value)) value.forEach((child) => inspectObjects(child, file));
    else if (value && typeof value === 'object') inspectObjects(value, file);
  }
}
for (const file of fs.readdirSync(localeDirectory).filter((file) => file.endsWith('.ts'))) {
  // Only the AST parser's copy is escaped; authored message values stay unchanged.
  const script = fs
    .readFileSync(path.join(localeDirectory, file), 'utf8')
    .replace(/<\/script/gi, (tag) => tag.replace('/', '\\/'));
  inspectObjects(
    parse(`<script lang="ts">${script}</script>`, { modern: true }).instance.content,
    file,
  );
}
const generated = spawnSync(
  process.execPath,
  [path.join(root, 'tools/i18n/generate.mjs'), '--check'],
  { encoding: 'utf8' },
);
if (generated.status !== 0)
  errors.push(generated.stderr.trim() || 'Generated JSON catalogues are stale');
function inventory(directory) {
  for (const entry of fs.readdirSync(directory, { withFileTypes: true })) {
    const file = path.join(directory, entry.name);
    if (entry.isDirectory()) inventory(file);
    else if (file.endsWith('.svelte') || file.endsWith('.vue')) {
      const source = fs.readFileSync(file, 'utf8');
      const relative = path.relative(root, file);
      errors.push(...inspectMarkup(source, relative));
      for (const match of source.matchAll(/\bt\(['"]([^'"]+)['"]/g))
        if (!messages.has(match[1])) errors.push(`${relative}: unknown message key ${match[1]}`);
    }
  }
}
inventory(path.join(root, 'frontend/src'));
if (errors.length) {
  console.error(errors.join('\n'));
  process.exitCode = 1;
} else console.log(`Translation check: ${messages.size} keys; resources and static markup valid`);
