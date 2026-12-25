// Turns uBlock Origin's scriptlets and redirect stubs into the resource format adblock-rust reads.
// Usage: node tools/scriptlets.mjs <uBlock checkout>/src lists/resources.json
import { readFileSync, writeFileSync, existsSync } from 'node:fs';
import { extname, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const [src, out] = process.argv.slice(2);
const load = f => import(pathToFileURL(resolve(src, f)));
const { builtinScriptlets } = await load('js/resources/scriptlets.js');
const redirects = (await load('js/redirect-resources.js')).default;
const b64 = data => Buffer.from(data).toString('base64');

const resources = builtinScriptlets.map(s => ({
    name: s.name,
    aliases: s.aliases ?? [],
    kind: { mime: s.name.endsWith('.fn') ? 'fn/javascript' : 'application/javascript' },
    content: b64(s.fn.toString()),
    dependencies: s.dependencies ?? [],
    // Bit 1: only lists we trust (uBlock's own) may use these.
    ...(s.requiresTrust ? { permission: 1 } : {}),
}));

const mimes = { '.js': 'application/javascript', '.html': 'text/html', '.txt': 'text/plain', '.css': 'text/css',
    '.json': 'application/json', '.xml': 'text/xml', '.gif': 'image/gif', '.png': 'image/png', '.mp3': 'audio/mp3', '.mp4': 'video/mp4' };
const taken = new Set(resources.flatMap(r => [r.name, ...r.aliases]));
for (const [name, { alias, params }] of redirects) {
    const file = resolve(src, 'web_accessible_resources', name);
    const mime = mimes[extname(name)] ?? (name === 'empty' ? 'text/plain' : undefined);
    // Stubs with params are extension pages, which only work inside uBlock itself.
    if (params || !mime || !existsSync(file)) { console.log('skipped', name); continue; }
    const aliases = [alias ?? []].flat().filter(a => !taken.has(a));
    if (taken.has(name)) { console.log('name clash', name); continue; }
    [name, ...aliases].forEach(n => taken.add(n));
    resources.push({ name, aliases, kind: { mime }, content: b64(readFileSync(file)) });
}
writeFileSync(out, JSON.stringify(resources));
console.log(resources.length, 'resources');
