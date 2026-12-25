// Fills a saved login into the visible sign-in form, after the user picked it.
function ({ host, username, password }) {
  if (location.hostname !== host || location.protocol !== 'https:') return;
  const seen = e => e.offsetParent !== null && !e.disabled && !e.readOnly;
  const write = (e, value) => {
    // Going around the element's own setter lets frameworks such as React notice the change.
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(e, value);
    for (const type of ['input', 'change']) e.dispatchEvent(new Event(type, { bubbles: true }));
  };
  const pass = [...document.querySelectorAll('input[type=password]')].find(seen);
  const inputs = [...((pass && pass.form) || document).querySelectorAll('input')].filter(e => seen(e) && ['text', 'email', 'tel'].includes(e.type));
  const before = pass ? inputs.filter(e => e.compareDocumentPosition(pass) & Node.DOCUMENT_POSITION_FOLLOWING) : [];
  const user = pass ? before.at(-1) : inputs.find(e => /user|email|login/i.test(e.autocomplete + e.name + e.id + e.type));
  if (user && username) write(user, username);
  if (pass) write(pass, password);
}
