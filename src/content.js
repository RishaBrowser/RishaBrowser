// Runs in every page before the page's own scripts. It leaves nothing behind that a page could look for:
// no globals, no DOM nodes, and the channel to the browser is taken off `window` before the page can see it.
function (rules, scriptlets) {
  const bridge = window.chrome && window.chrome.webview;
  if (bridge) delete window.chrome.webview;
  if (location.hostname !== rules.host) return;

  // Pages that were not used for a while are let go, but never with something typed into them.
  if (bridge) {
    const post = bridge.postMessage.bind(bridge);
    let typed = false;
    addEventListener('input', e => { if (e.isTrusted && !typed) { typed = true; post('{"typed":true}'); } }, true);
  }

  if (rules.gpc) {
    Object.defineProperty(Navigator.prototype, 'globalPrivacyControl', { get: () => true, configurable: true, enumerable: true });
  }
  scriptlets();

  const sheet = new CSSStyleSheet();
  const addCss = css => {
    for (const rule of css) try { sheet.insertRule(rule, sheet.cssRules.length); } catch {}
    keepSheet();
  };
  // Pages that assign their own adoptedStyleSheets would drop ours.
  const keepSheet = () => {
    if (sheet.cssRules.length && !document.adoptedStyleSheets.includes(sheet)) document.adoptedStyleSheets.push(sheet);
  };
  addCss(rules.css);

  const matcher = (text, whole) => {
    const re = /^\/(.+)\/([imsu]*)$/.exec(text);
    if (re) { const r = new RegExp(re[1], re[2]); return s => r.test(s); }
    return whole ? s => s === text : s => s.includes(text);
  };
  const byStyle = pseudo => (els, arg) => {
    const i = arg.indexOf(':'), prop = arg.slice(0, i).trim(), ok = matcher(arg.slice(i + 1).trim(), true);
    return els.filter(e => ok(getComputedStyle(e, pseudo).getPropertyValue(prop)));
  };
  const operators = {
    // shortcut: sibling combinators (+ ~) after another operator match nothing, add them if a list needs it.
    'css-selector': (els, arg) => els === null ? [...document.querySelectorAll(arg)]
      : /^\s*[\s>]/.test(arg) ? els.flatMap(e => [...e.querySelectorAll(':scope ' + arg)])
      : els.filter(e => e.matches(arg)),
    'has-text': (els, arg) => { const ok = matcher(arg); return els.filter(e => ok(e.textContent)); },
    'min-text-length': (els, arg) => els.filter(e => e.textContent.length >= +arg),
    'matches-path': (els, arg) => matcher(arg)(location.pathname + location.search) ? els ?? [document.documentElement] : [],
    'matches-attr': (els, arg) => {
      const [, name, value] = /^"?(.+?)"?(?:="?(.*?)"?)?$/.exec(arg), named = matcher(name, true);
      const ok = value === undefined ? () => true : matcher(value, true);
      return els.filter(e => [...e.attributes].some(a => named(a.name) && ok(a.value)));
    },
    'matches-css': byStyle(null),
    'matches-css-before': byStyle('::before'),
    'matches-css-after': byStyle('::after'),
    'upward': (els, arg) => els.map(e => {
      if (!/^\d+$/.test(arg)) return e.parentElement && e.parentElement.closest(arg);
      for (let n = +arg; n-- && e;) e = e.parentElement;
      return e;
    }).filter(Boolean),
    'xpath': (els, arg) => (els ?? [document]).flatMap(e => {
      const r = document.evaluate(arg, e, null, XPathResult.ORDERED_NODE_SNAPSHOT_TYPE, null);
      return Array.from({ length: r.snapshotLength }, (_, i) => r.snapshotItem(i)).filter(n => n.nodeType === 1);
    }),
  };
  const act = (e, action) => {
    if (!action) e.style.setProperty('display', 'none', 'important');
    else if (action.type === 'remove') e.remove();
    else if (action.type === 'style') e.style.cssText += ';' + action.arg;
    else if (action.type === 'remove-attr') e.removeAttribute(action.arg);
    else if (action.type === 'remove-class') e.classList.remove(action.arg);
  };
  const runProcedural = () => {
    for (const { selector, action } of rules.procedural) {
      try { selector.reduce((els, op) => operators[op.type](els, op.arg), null).forEach(e => act(e, action)); } catch {}
    }
  };

  const generic = rules.generic && bridge && window === top;
  if (!generic && !rules.procedural.length && !rules.css.length) return;
  const seen = new Set();
  let classes = [], ids = [], timer = 0;
  const note = (name, list, kind) => {
    if (name && !seen.has(kind + name)) { seen.add(kind + name); list.push(name); }
  };
  const scan = e => { note(e.id, ids, '#'); for (const c of e.classList) note(c, classes, '.'); };
  if (generic) bridge.addEventListener('message', e => addCss(e.data));
  const flush = () => {
    timer = 0;
    keepSheet();
    if (rules.procedural.length) runProcedural();
    if (generic && (classes.length || ids.length)) { bridge.postMessage(JSON.stringify({ classes, ids })); classes = []; ids = []; }
  };
  new MutationObserver(records => {
    if (generic) for (const r of records) {
      if (r.type === 'attributes') scan(r.target);
      else for (const n of r.addedNodes) if (n.nodeType === 1) { scan(n); n.querySelectorAll('[id],[class]').forEach(scan); }
    }
    timer ||= setTimeout(flush, 60);
  }).observe(document, { childList: true, subtree: true, attributes: generic, attributeFilter: generic ? ['class', 'id'] : undefined });
}
