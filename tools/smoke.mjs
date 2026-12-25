// Opens the welcome page and then a real page in a built trial, on any system: the page must load, and what it asks from trackers must not.
// Usage: node tools/smoke.mjs <risha-trial> [folder for pictures] [command that writes a picture of the screen to the file named after it]
//        node tools/smoke.mjs <risha> --again   opens the full version twice, on a computer where it was never used: the second time must be quick
import { execSync, spawn } from 'node:child_process';
import http from 'node:http';

const [exe, folder, picture] = process.argv.slice(2);
const sleep = ms => new Promise(r => setTimeout(r, ms));
const shot = name => { if (picture) try { execSync(`${picture} "${folder}/${name}.png"`, { stdio: 'inherit' }); } catch { console.log('no picture of', name); } };
let report, opened, asked;
const since = () => Date.now() - opened;
const server = http.createServer((q, a) => {
  if (q.method === 'POST') { let body = ''; q.on('data', d => body += d).on('end', () => { report = JSON.parse(body); a.end(); }); return; }
  if (q.url === '/') asked ??= since();
  a.setHeader('content-type', q.url === '/own.js' ? 'text/javascript' : 'text/html; charset=utf-8');
  a.end(q.url === '/own.js' ? 'r.own = true' : `<!doctype html><title>Smoke</title><body style="font:40px sans-serif;background:#dfe8ff">Risha draws this page<script>r = { gpc: navigator.globalPrivacyControl }</script><script src="/own.js"></script><script>
    const size = (key, url) => fetch(url, { mode: 'no-cors' }).then(a => r[key] = 'answered').catch(() => r[key] = 'blocked');
    const script = (key, url) => new Promise(done => document.body.append(Object.assign(document.createElement('script'), { src: url, onload: () => done(r[key] = 'loaded'), onerror: () => done(r[key] = 'blocked') })));
    Promise.all([size('tracker', 'https://connect.facebook.net/en_US/fbevents.js'), script('ad', 'https://securepubads.g.doubleclick.net/tag/js/gpt.js'), script('plain', 'https://cdnjs.cloudflare.com/ajax/libs/jquery/3.7.1/jquery.min.js')])
      .then(() => { r.tracking = typeof fbq; r.realAds = !!window.googletag?.getVersion?.(); return fetch('/', { method: 'POST', body: JSON.stringify(r) }); });</script>`);
});
await new Promise(r => server.listen(0, '127.0.0.1', r));

const open = (...args) => { const app = spawn(exe, args, { stdio: 'inherit' }); app.on('exit', code => app.over = code ?? 'signal'); return app; };
const visit = async () => {
  report = asked = undefined; opened = Date.now();
  const app = open(`http://127.0.0.1:${server.address().port}/`);
  while (!report && since() < 90000) await sleep(100);
  console.log('page asked for after', asked, 'ms and finished after', since(), 'ms');
  return app;
};
const end = good => { console.log(good ? 'all passed' : 'FAIL'); process.exit(good ? 0 : 1); };

if (folder === '--again') {
  const times = [];
  for (let i = 0; i < 2; i++) { const app = await visit(); times.push(asked); await sleep(1500); app.kill(); await sleep(1500); }
  end(times[0] && times[1] < Math.max(5000, times[0] / 3));
}

let app = open(); await sleep(9000);
if (app.over !== undefined) { console.log('FAIL it ended by itself:', app.over); process.exit(1); }
shot('welcome'); app.kill(); await sleep(1500);

app = await visit(); await sleep(1500); shot('page'); app.kill();
console.log(report);
end(report?.own && report.gpc === true && report.plain === 'loaded' && !report.realAds && (report.tracker === 'blocked' || process.platform === 'win32'));
