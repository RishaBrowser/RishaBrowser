// Runs in an extension's popup before its own scripts.
function (site) {
  // The popup is a view of its own, so the engine takes it for the active tab instead of the page beside it.
  const tabs = globalThis.chrome?.tabs;
  if (tabs?.query) {
    const query = tabs.query.bind(tabs);
    tabs.query = (want, done) => {
      const found = (async () => {
        if (want?.active) {
          const same = (await query({})).filter(t => t.url === site).sort((a, b) => b.lastAccessed - a.lastAccessed);
          if (same.length) return [same[0]];
        }
        return query(want);
      })();
      return done ? void found.then(done) : found;
    };
  }
  // The window around it follows its size.
  addEventListener('DOMContentLoaded', () => {
    const { body } = document, px = parseFloat;
    const tell = () => {
      const s = getComputedStyle(body);
      ipc.postMessage(JSON.stringify([
        Math.max(body.scrollWidth, body.offsetWidth) + px(s.marginLeft) + px(s.marginRight),
        Math.max(body.scrollHeight, body.offsetHeight) + px(s.marginTop) + px(s.marginBottom),
      ]));
    };
    new ResizeObserver(tell).observe(body);
  });
}
