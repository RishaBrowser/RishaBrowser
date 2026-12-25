// The part of `chrome` that content scripts use most, for Linux, whose engine has no extensions of its own.
// It runs in the extension's own world, where pages cannot see it. There is no background page to talk to.
// shortcut: storage lasts as long as the page, connect it to the browser's store if an extension needs more.
function (manifest, messages) {
  if (globalThis.browser) return;
  const answer = (value, done) => (typeof done === 'function' ? void done(value) : Promise.resolve(value));
  const event = () => ({ addListener() {}, removeListener() {}, hasListener: () => false });
  const area = () => {
    const data = new Map();
    return {
      get(keys, done) {
        if (typeof keys === 'function') [keys, done] = [null, keys];
        const defaults = keys && typeof keys === 'object' && !Array.isArray(keys) ? keys : {};
        const names = keys == null ? [...data.keys()] : typeof keys === 'string' ? [keys] : Array.isArray(keys) ? keys : Object.keys(keys);
        const found = { ...defaults };
        for (const name of names) if (data.has(name)) found[name] = data.get(name);
        return answer(found, done);
      },
      set(values, done) { for (const [name, value] of Object.entries(values)) data.set(name, value); return answer(undefined, done); },
      remove(keys, done) { for (const name of [keys].flat()) data.delete(name); return answer(undefined, done); },
      clear(done) { data.clear(); return answer(undefined, done); },
      onChanged: event(),
    };
  };
  const nobody = (...args) => typeof args.at(-1) === 'function' ? void args.at(-1)() : Promise.reject(new Error('Could not establish connection. Receiving end does not exist.'));
  const texts = Object.fromEntries(Object.entries(messages ?? {}).map(([name, m]) => [name.toLowerCase(), m]));
  globalThis.chrome = globalThis.browser = {
    runtime: { id: manifest.name, getManifest: () => manifest, getURL: path => path, sendMessage: nobody, onMessage: event(),
      connect: () => ({ postMessage() {}, disconnect() {}, onMessage: event(), onDisconnect: event() }) },
    storage: { local: area(), sync: area(), session: area(), onChanged: event() },
    i18n: {
      getUILanguage: () => navigator.language,
      getMessage(name, values = []) {
        const m = texts[name.toLowerCase()];
        if (!m) return '';
        const fill = text => text.replace(/\$(\d)/g, (_, n) => [values].flat()[n - 1] ?? '');
        return fill(m.message.replace(/\$(\w+)\$/g, (all, key) => m.placeholders?.[key.toLowerCase()]?.content ?? all));
      },
    },
  };
}
