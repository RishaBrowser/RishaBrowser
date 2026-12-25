chrome.runtime.onMessage.addListener((message, sender, reply) => {
  chrome.storage.local.set({ message }).then(() => chrome.storage.local.get('message')).then(saved => reply(saved.message));
  return true;
});
