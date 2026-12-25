// Checks ui/lang.js: every text exists in all five languages, takes the same values in each, and every key in use is there.
import { readFileSync, readdirSync } from 'node:fs';
const read = path => readFileSync(new URL('../' + path, import.meta.url), 'utf8');
const { LANGS, TEXT, TIPS } = new Function(read('ui/lang.js') + '; return { LANGS, TEXT, TIPS };')();
const wrong = [], blanks = text => (text.match(/\{\d\}/g) ?? []).sort().join();
for (const [key, row] of Object.entries(TEXT)) {
  if (row.length !== Object.keys(LANGS).length || row.some(t => !t.trim())) wrong.push(key + ': incomplete');
  if (row.some(t => blanks(t) !== blanks(row[0]))) wrong.push(key + ': different values');
  if (/[\u0600-\u06ff]/.test(row.slice(1).join(''))) wrong.push(key + ': Arabic in another language');
}
for (const code of Object.keys(LANGS)) if (!TIPS[code]?.length) wrong.push('no tips in ' + code);
const page = read('ui/index.html'), rust = readdirSync(new URL('../src', import.meta.url)).filter(f => f.endsWith('.rs')).map(f => read('src/' + f)).join('\n');
const all = (text, pattern) => [...text.matchAll(pattern)].map(m => m[1]);
const used = new Set([...all(page, /\bT\('(\w+)'[,)]/g), ...all(page, /data-t="(\w+)"/g), ...all(page, /'(ext_\w+)'/g), ...all(rust, /json!\(\["(\w+)"/g), ...all(rust, /\b(?:Ok|Err|ok_or)\("(\w+_\w+)"/g)]);
for (const key of used) if (!TEXT[key]) wrong.push(key + ': used but missing');
for (const [name, text] of [['ui/index.html', page], ['src', rust.split(/mod tests/)[0]]]) if (/[\u0600-\u06ff]/.test(text)) wrong.push(name + ': text outside the language file');
const everything = page + rust; for (const key of Object.keys(TEXT)) if (!new RegExp(`['"]${key.replace(/_\d$/, '_')}['"]`).test(everything)) wrong.push(key + ': never used');
console.log(wrong.join('\n') || `${Object.keys(TEXT).length} texts complete in ${Object.keys(LANGS).length} languages`); process.exit(wrong.length ? 1 : 0);
