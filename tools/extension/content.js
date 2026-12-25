chrome.runtime.sendMessage('hello').then(reply => { document.documentElement.dataset.extension = reply; });
