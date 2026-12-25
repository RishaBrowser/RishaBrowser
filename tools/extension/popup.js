window.site = chrome.tabs.query({ active: true, currentWindow: true }).then(([tab]) => tab.url);
