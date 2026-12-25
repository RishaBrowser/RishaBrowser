// Drives a real trial build and behaves like a site hunting for ad blockers.
// Usage: node tools/e2e.mjs <risha.exe> [folder for screenshots]
import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, readdirSync, writeFileSync } from 'node:fs';
import http from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const [exe, shots] = process.argv.slice(2);
const DEBUG = 9333;
if (shots) mkdirSync(shots, { recursive: true });
let failed = 0;
const check = (name, ok, detail = '') => { console.log(ok ? 'ok  ' : 'FAIL', name, typeof detail === 'string' ? detail : JSON.stringify(detail)); if (!ok) failed++; };
const sleep = ms => new Promise(r => setTimeout(r, ms));
const until = async (f, ms = 12000) => {
  for (const end = Date.now() + ms; Date.now() < end; await sleep(80)) { try { const v = await f(); if (v) return v; } catch {} }
};

class Page {
  static async find(match, ms) {
    const target = await until(async () => (await (await fetch(`http://127.0.0.1:${DEBUG}/json`)).json()).find(t => t.type === 'page' && match(t)), ms);
    if (!target) throw new Error('page not found: ' + match);
    const page = new Page();
    page.waiting = new Map(); page.n = 0;
    page.ws = new WebSocket(target.webSocketDebuggerUrl);
    page.ws.onmessage = e => { const m = JSON.parse(e.data); page.waiting.get(m.id)?.(m); page.waiting.delete(m.id); };
    await new Promise((ok, no) => { page.ws.onopen = ok; page.ws.onerror = no; });
    return page;
  }
  send(method, params = {}) { return new Promise(r => { this.waiting.set(++this.n, r); this.ws.send(JSON.stringify({ id: this.n, method, params })); }); }
  async eval(expression) {
    const { result } = await this.send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true, userGesture: true });
    if (result.exceptionDetails) throw new Error(result.exceptionDetails.exception?.description ?? 'script error');
    return result.result.value;
  }
  async shot(name) {
    if (!shots) return;
    const { result } = await this.send('Page.captureScreenshot', { format: 'png' });
    writeFileSync(join(shots, name + '.png'), Buffer.from(result.data, 'base64'));
  }
}

const seen = `{ webview: 'webview' in (window.chrome ?? {}), ipc: 'ipc' in window, gpc: navigator.globalPrivacyControl }`;
const detector = port => `<!doctype html><title>Detector</title><script>window.r = ${seen};</script>
<div id="bait" class="ad-slot AdSense ad_banner" style="position:absolute;left:-9999px;width:10px;height:10px">&nbsp;</div>
<div id="ad" class="ad-slot">Buy now</div><p id="text">Article</p>
<script src="https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js" onload="r.script='loaded'" onerror="r.script='error'"></script>
<img src="https://ad.doubleclick.net/x.gif" onload="r.image='loaded'" onerror="r.image='error'">
<script>
  const get = (key, url, o) => fetch(url, o).then(async a => r[key] = a.status + ':' + (await a.text()).length).catch(() => r[key] = 'error');
  get('fetch', 'https://securepubads.g.doubleclick.net/tag/js/gpt.js');
  get('tracker', 'https://connect.facebook.net/en_US/fbevents.js', { credentials: 'include' });
  addEventListener('message', e => r.frame = e.data);
</script><iframe src="http://127.0.0.1:${port}/frame"></iframe>`;
const server = http.createServer((q, a) => {
  if (q.url === '/redirect') { a.writeHead(302, { location: `http://127.0.0.1:${server.address().port}/` }); return a.end(); }
  a.setHeader('content-type', 'text/html; charset=utf-8');
  a.end(q.url === '/frame' ? `<script>parent.postMessage(${seen}, '*')</script>` : detector(server.address().port));
});
await new Promise(r => server.listen(0, r));
// Not plain localhost: EasyList switches generic hiding off there, as a courtesy to developers.
const port = server.address().port, site = `http://news.localhost:${port}/`, other = `http://127.0.0.1:${port}/`;

const app = spawn(exe, [], { env: { ...process.env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${DEBUG}` }, stdio: ['ignore', 'inherit', 'inherit'] });
const exited = new Promise(r => app.on('exit', r));
const folder = join(tmpdir(), `risha-trial-${app.pid}`);
const started = Date.now();
try {
  // The first start on a new computer takes many seconds, while Windows scans the file.
  const ui = await Page.find(t => !t.url.startsWith('http'), 60000).catch(async e => {
    console.log('ended:', app.exitCode, 'pages:', await fetch(`http://127.0.0.1:${DEBUG}/json`).then(a => a.text()).catch(String)); throw e;
  });
  await until(() => ui.eval('!!S'));
  console.log('interface ready after', Date.now() - started, 'ms');
  const state = () => ui.eval('S');
  const go = async url => { await ui.eval(`send('go', { text: ${JSON.stringify(url)} })`); };
  const report = async (page, url) => until(async () => { const r = await page.eval(`location.href === ${JSON.stringify(url)} && window.r`); return r?.frame && r.script && r.image && r.fetch && r.tracker && r; });

  check('first run shows the welcome page', (await state()).tabs[0].page === 'welcome');
  await sleep(500); await ui.shot('welcome-language');
  const tongues = await ui.eval(`[...document.querySelectorAll('.langs button')].map(b => b.textContent)`);
  check('which asks for the language first', tongues.length === 5 && (await state()).lang === '', tongues.join(' '));
  for (const code of ['en', 'es', 'fr', 'zh', 'ar']) {
    await ui.eval(`document.querySelector('.langs [lang=${code}]').click()`);
    check('speaks ' + code + ' at once', await until(() => ui.eval(`S.lang === '${code}' && document.querySelector('h1').textContent === TEXT.choose_language[CODES.indexOf('${code}')] && document.documentElement.dir === '${code === 'ar' ? 'rtl' : 'ltr'}'`)));
  }
  await ui.eval(`document.querySelector('.act.main').click()`); await sleep(400); await ui.shot('welcome');
  await ui.eval(`send('set', { key: 'theme', value: 'champagne' })`);
  const tint = () => ui.eval(`getComputedStyle(document.documentElement).getPropertyValue('--mid')`);
  check('theme changes at once', await until(async () => (await state()).theme === 'champagne'));
  const shades = new Set(); for (let i = 0; i < 12; i++) { shades.add(await tint()); await sleep(80); }
  check('and its colours fade over', shades.size > 3 && /211, 196, 164|#D3C4A4/i.test([...shades].at(-1)), [...shades].join(' '));
  await sleep(400); await ui.shot('welcome-champagne');
  await ui.eval(`send('set', { key: 'theme', value: 'smoke' }); step = 3; renderPage(true)`);
  await sleep(400); await ui.shot('welcome-import');
  await ui.eval(`send('onboarded')`);
  check('then opens a new tab', await until(async () => (await state()).tabs[0].page === 'new'));
  await sleep(500); await ui.shot('newtab');

  await go(site);
  const page = await Page.find(t => t.url.startsWith(site));
  let r = await report(page, site);
  check('blocked ad script looks loaded', r?.script === 'loaded', r ?? 'no report');
  check('blocked ad image looks loaded', r?.image === 'loaded');
  check('blocked ad request looks successful', /^200:[1-9]/.test(r?.fetch), r?.fetch);
  check('tracker is stopped', r?.tracker === '200:0', r?.tracker);
  const height = id => page.eval(`document.getElementById('${id}').offsetHeight`);
  check('visible ad is hidden', await until(async () => await height('ad') === 0));
  check('bait element is left alone', await height('bait') > 0);
  check('article is untouched', await height('text') > 0);
  check('counters reach the toolbar', await until(async () => { const t = (await state()).tabs[0]; return t.ads > 0 && t.trackers > 0; }), (await state()).tabs[0]);

  let clean = 0;
  for (let i = 0; i < 12; i++) {
    const url = i % 2 ? site : other;
    await page.eval(`location.href = ${JSON.stringify(url)}; 0`);
    r = await report(page, url);
    if (r && !r.webview && !r.ipc && r.gpc && !r.frame.webview && !r.frame.ipc && r.frame.gpc) clean++; else console.log('     leak', i, JSON.stringify(r));
  }
  check('no trace of the browser in 12 loads, frames included', clean === 12, clean + '/12');

  await ui.eval(`send('set_trackers', { on: false })`); await sleep(300);
  check('trackers cannot be allowed outside the settings', (await state()).trackers === true);
  await go(site); await report(page, site);
  await ui.eval(`send('site_ads', { allow: true })`);
  check('ads can be allowed on one site', await until(async () => (await state()).site_ads));
  r = await until(async () => { const r = await report(page, site); return r && await height('ad') > 0 && r; });
  check('trackers stay blocked there', r?.tracker === '200:0', r ?? 'no report');

  let first = 0;
  for (let i = 0; i < 4; i++) {
    await ui.eval(`send('new_tab')`);
    await until(async () => (await state()).tabs.length === 2);
    await go(i % 2 ? other : site + 'redirect');
    const fresh = await Page.find(t => t.url === other);
    r = await report(fresh, other);
    if (r && !r.webview && r.gpc && !r.frame.webview) first++; else console.log('     leak in a new tab', i, JSON.stringify(r));
    await ui.eval(`send('close_tab', { id: S.active })`);
    await until(async () => (await state()).tabs.length === 1);
    await until(async () => !(await (await fetch(`http://127.0.0.1:${DEBUG}/json`)).json()).some(t => t.url === other));
  }
  check('nor in the first page of a new tab', first === 4, first + '/4');

  // Debug builds only: nobody waits five minutes here.
  const home = (await state()).active, open = async url => (await fetch(`http://127.0.0.1:${DEBUG}/json`).then(r => r.json())).some(t => t.url === url);
  await ui.eval(`send('new_tab')`); await until(async () => (await state()).tabs.length === 2);
  await go(other + 'left'); const left = await Page.find(t => t.url === other + 'left'); await report(left, other + 'left');
  const tab = (await state()).active, leave = async () => { await ui.eval(`send('select_tab', { id: ${home} })`); await until(async () => (await state()).active === home); await sleep(300); await ui.eval(`send('drop_hidden')`); };
  await leave();
  if (await until(async () => !(await open(other + 'left')), 3000)) {
    check('a page left alone is let go, its tab stays', (await state()).tabs.find(t => t.id === tab).title === 'Detector');
    await ui.eval(`send('select_tab', { id: ${tab} })`);
    const again = await Page.find(t => t.url === other + 'left'); r = await report(again, other + 'left');
    check('and is back when opened, protected', r && !r.webview && r.gpc && !r.frame.webview && r.frame.gpc && r.tracker === '200:0', r ?? 'no report');
    await again.eval(`document.body.prepend(Object.assign(document.createElement('input'), { id: 'typed' })); document.getElementById('typed').focus()`);
    await again.send('Input.insertText', { text: 'draft' }); await sleep(200);
    await leave(); await sleep(1200);
    check('but never with something typed into it', await open(other + 'left') && await again.eval(`document.getElementById('typed').value`) === 'draft');
  } else console.log('skip the check of pages left alone, this build waits five minutes');
  await ui.eval(`send('close_tab', { id: ${tab} })`); await until(async () => (await state()).tabs.length === 1);

  await ui.eval(`send('new_tab')`);
  check('second tab opens without a web view', await until(async () => (await state()).tabs.length === 2 && (await state()).tabs[1].page === 'new'));
  const { stats } = await state();
  check('statistics add up', stats.ads > 0 && stats.trackers > 0 && stats.days[6] === stats.ads + stats.trackers && stats.hosts[0][1] > 0 && await ui.eval(`document.querySelectorAll('#stats .stat').length`) === 4, stats);
  await sleep(400); await ui.shot('statistics');

  // Both sounds drawn into memory: heard, never distorted, over in time.
  const heard = await ui.eval(`Promise.all([[true, 50], [false, 50], [true, 100], [false, 100], [true, 0]].map(async ([opening, volume]) => { const c = new OfflineAudioContext(1, 48000, 48000); play(c, opening, volume); const d = (await c.startRendering()).getChannelData(0); let peak = 0, last = 0; d.forEach((v, i) => { peak = Math.max(peak, Math.abs(v)); if (Math.abs(v) > .001) last = i / 48000; }); return [peak, last]; }))`);
  check('two sounds, soft and short', heard.slice(0, 4).every(([peak, last]) => peak > .03 && peak < .9 && last < .5), heard);
  check('louder, softer and silent by the volume', heard[2][0] > heard[0][0] * 1.4 && heard[4][0] === 0);
  const noisy = async cmd => { await until(() => ui.eval('!audio')); await ui.eval(cmd); return !!(await until(() => ui.eval('!!audio'), 900)); };
  check('one plays when a tab opens', await noisy(`send('new_tab')`));
  check('and when it closes', await noisy(`send('close_tab', { id: S.active })`));
  await ui.eval(`send('set', { key: 'sounds', value: 'off' })`); await until(async () => !(await state()).sounds);
  check('and none when switched off', !(await noisy(`send('new_tab')`))); await ui.eval(`send('close_tab', { id: S.active })`);
  await until(async () => (await state()).tabs.length === 2);
  await ui.eval(`send('settings')`);
  await until(async () => (await state()).tabs[1].page === 'settings'); await sleep(500); await ui.shot('settings');
  const beside = () => ui.eval(`JSON.stringify([...document.querySelectorAll('.who')].map(w => { const i = w.lastChild, r = document.createRange(); r.selectNode(w.firstChild); const a = r.getBoundingClientRect(), b = i.getBoundingClientRect(); return [w.textContent, i.naturalWidth ?? 0, Math.round(b.left - a.right), Math.round(b.height), Math.round(a.height), Math.round(b.top + b.height / 2 - a.top - a.height / 2), Math.round(document.documentElement.dir === 'rtl' ? w.closest('ul').getBoundingClientRect().right - b.right : a.left - w.closest('ul').getBoundingClientRect().left)]; }))`).then(JSON.parse);
  const icons = await beside();
  if (icons.length) check('each browser has its picture right of its name, as tall as the text', icons.every(([, width, gap, high, text, off, edge]) => edge < 4 && width === 48 && gap > 2 && gap < 12 && Math.abs(high - text) <= 4 && Math.abs(off) <= 1), icons);
  else console.log('skip the browser pictures, no other browser here');
  await ui.eval(`document.querySelector('.who')?.scrollIntoView({ block: 'center' })`); await ui.shot('browsers');
  const slider = async () => JSON.parse(await ui.eval(`JSON.stringify((({ disabled, value }) => [disabled, value])(document.querySelector('.volume input')))`));
  check('the volume rests while sounds are off', (await state()).sounds === false && (await slider())[0]);
  await ui.eval(`document.querySelector('.switch').click()`); await until(async () => !(await slider())[0]);
  await ui.eval(`{ const s = document.querySelector('.volume input'); s.value = 80; s.dispatchEvent(new Event('input')); s.dispatchEvent(new Event('change')); }`);
  check('and is kept once they are on', await until(async () => (await state()).volume === 80 && (await slider())[1] === '80') && await ui.eval(`document.querySelector('.volume output').textContent`) === '80%', await slider());
  await ui.eval(`document.querySelector('.volume').scrollIntoView({ block: 'center' })`); await ui.shot('volume');
  await ui.eval(`send('set', { key: 'volume', value: '101' })`); await sleep(200); check('nothing but 0 to 100 is taken', (await state()).volume === 80);
  await ui.eval(`send('set', { key: 'sounds', value: 'off' })`);
  const hint = () => ui.eval(`$('toast').className === 'show tip' && $('toast').textContent`);
  check('hints come every 30 seconds for 5', await ui.eval('tipEvery === 30000 && tipFor === 5000') && !(await hint()));
  await ui.eval('tipEvery = 900; tipFor = 500; tips(true)');
  const jokes = new Set(); for (let i = 0; i < 2; i++) { const text = await until(hint, 3000); jokes.add(text); if (!i) await ui.shot('hint'); check('a hint leaves again', await until(async () => !(await hint()), 3000)); }
  check('Arabic only gets its jokes', jokes.size === 2 && await ui.eval(`${JSON.stringify([...jokes])}.every(t => TIPS.ar.includes(t))`), [...jokes].join(' | '));
  await ui.eval(`send('new_tab')`); await until(async () => (await state()).tabs.length === 3); await sleep(1200);
  check('and none outside the settings', !(await hint())); await ui.eval(`send('close_tab', { id: S.active })`); await until(async () => (await state()).tabs.length === 2);
  await ui.eval(`tipEvery = 30000; send('select_tab', { id: S.tabs[1].id })`); await until(async () => { const s = await state(); return s.tabs.find(t => t.id === s.active).page === 'settings'; });
  await ui.eval(`send('set_trackers', { on: false })`);
  check('trackers can be allowed in the settings', await until(async () => (await state()).trackers === false));
  await ui.eval(`send('set_trackers', { on: true })`);
  await until(async () => (await state()).trackers);
  await ui.eval(`send('import_file', { name: 'p.csv', text: 'url,username,password\\nhttps://example.com/login,sara,"s,1"\\n' })`);
  for (const [engine, start] of [['google', 'https://www.google.com/search?q='], ['brave', 'https://search.brave.com/search?q='], ['bing', 'https://www.bing.com/search?q='], ['duckduckgo', 'https://duckduckgo.com/?q=']]) {
    // The real control in the settings, then a real search in a tab of its own.
    await ui.eval(`{ const s = document.querySelector('#engine'); s.value = '${engine}'; s.dispatchEvent(new Event('change')); }`);
    await until(async () => (await state()).engine === engine);
    const settings = (await state()).active;
    await ui.eval(`send('new_tab')`); await until(async () => (await state()).active !== settings);
    await go('hello world');
    const url = await until(async () => { const s = await state(); return s.tabs.find(t => t.id === s.active).url; });
    check('searches with ' + engine, url?.startsWith(start + 'hello+world'), url);
    await ui.eval(`send('close_tab', { id: S.active }); send('select_tab', { id: ${settings} })`);
    await until(async () => (await state()).active === settings);
    await until(() => ui.eval(`!!document.querySelector('#engine')`));
  }
  // Debug builds only: optimised ones have no way in but the system's own dialog.
  await ui.eval(`send('stage_extension', { path: ${JSON.stringify(join(import.meta.dirname, 'extension'))} })`);
  if (await until(async () => (await state()).staged, 3000)) {
    const settings = (await state()).active;
    check('an extension says what it can reach first', (await state()).staged.sites[0] === '<all_urls>' && !(await state()).extensions.length);
    await sleep(300); await ui.eval(`document.querySelector('.warn').scrollIntoView({ block: 'center' })`); await ui.shot('extension-ask');
    await ui.eval(`[...document.querySelectorAll('.warn button')].find(b => b.textContent === T('add')).click()`);
    const added = await until(async () => { const [e] = (await state()).extensions; return e?.id && e; });
    check('then it is added', !!added, added || await ui.eval('JSON.stringify(notes)'));
    await sleep(300); await ui.shot('extension-list');

    await ui.eval(`send('new_tab')`); await until(async () => (await state()).active !== settings);
    const here = other + 'extended';
    await go(here);
    const extended = await Page.find(t => t.url === here);
    check('it runs on pages, background and storage included', await until(() => extended.eval(`document.documentElement.dataset.extension === 'hello'`)));
    r = await report(extended, here);
    check('with the page still protected', r && !r.webview && r.gpc && !r.frame.webview && r.script === 'loaded' && r.tracker === '200:0', r);
    check('and cannot touch the interface', !(await ui.eval('document.documentElement.dataset.extension')) && !(await fetch(`http://127.0.0.1:${DEBUG}/json`).then(r => r.json())).some(t => t.type === 'service_worker' && !t.url.startsWith('chrome-extension://' + added.id)));

    await ui.eval(`document.getElementById('ext').click()`); await sleep(200); await ui.shot('extension-panel');
    await ui.eval(`document.querySelector('#drawer .row').click()`);
    const popup = await Page.find(t => t.url.endsWith('/popup.html'));
    check('its popup opens and knows the page beside it', await until(async () => await popup.eval('window.site') === here), await popup.eval('window.site'));
    check('and gets the size it wants', await until(() => popup.eval('innerWidth === 300 && innerHeight === 220')), await popup.eval('[innerWidth, innerHeight]'));
    await sleep(600);
    check('and stays open', await popup.eval('1') === 1);
    await ui.eval(`send('select_tab', { id: ${settings} })`);
    check('and closes when leaving', await until(async () => !(await fetch(`http://127.0.0.1:${DEBUG}/json`).then(r => r.json())).some(t => t.url.endsWith('/popup.html'))));

    await ui.eval(`send('enable_extension', { folder: S.extensions[0].folder, on: false })`);
    await until(async () => !(await state()).extensions[0].enabled); await sleep(300);
    await extended.eval(`location.reload(); 0`); await sleep(300); await report(extended, here);
    check('switched off, it leaves pages alone', !(await extended.eval('document.documentElement.dataset.extension')));
    await ui.eval(`send('enable_extension', { folder: S.extensions[0].folder, on: true })`);
    await until(async () => (await state()).extensions[0].enabled); await sleep(300);
    await extended.eval(`location.reload(); 0`);
    check('switched on, it is back', await until(() => extended.eval(`document.documentElement.dataset.extension === 'hello'`)));
    await ui.eval(`send('remove_extension', { folder: S.extensions[0].folder })`);
    await until(async () => !(await state()).extensions.length); await sleep(300);
    check('removed, its files are gone', readdirSync(join(folder, 'extensions')).length === 0, readdirSync(join(folder, 'extensions')));
    await ui.eval(`send('close_tab', { id: S.tabs.at(-1).id })`); await until(async () => (await state()).tabs.length === 2);
  } else console.log('skip extension checks, this build only takes them from the dialog');
  await ui.eval(`send('close_tab', { id: S.active })`);
  check('closing a tab returns to the other', await until(async () => (await state()).tabs.length === 1));

  await go('https://example.com/');
  if (await until(async () => (await state()).tabs[0].title === 'Example Domain')) {
    check('imported login is offered on its site', (await until(async () => { const l = (await state()).logins; return l.length && l; }))?.[0] === 'sara');
    await page.eval(`document.body.innerHTML = '<form><input type=email id=u><input type=password id=p></form>'; 0`);
    await ui.eval(`send('fill_login', { username: 'sara' })`);
    check('and fills the form', await until(() => page.eval(`document.getElementById('u').value === 'sara' && document.getElementById('p').value === 's,1'`), 4000),
      await page.eval(`JSON.stringify({ html: document.body.innerHTML.slice(0, 200), at: location.href, shown: [...document.querySelectorAll('input')].map(e => [e.type, e.offsetParent !== null, e.value]) })`));
  } else console.log('skip login check, example.com did not load');

  check('files exist only in the trial folder', existsSync(folder), folder);
  await ui.eval(`send('quit')`).catch(() => {});
  check('quits', await Promise.race([exited.then(() => true), sleep(15000).then(() => false)]));
  check('and leaves nothing on disk', !existsSync(folder));
} catch (e) {
  check('run finished', false, e.stack);
} finally {
  app.kill(); server.close();
}
console.log(failed ? `${failed} failed` : 'all passed');
process.exit(failed ? 1 : 0);
