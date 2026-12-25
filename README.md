<p align="center"><img src="docs/images/banner-en.webp" width="100%" alt="Risha"></p>

<p align="center"><a href="docs/README.ar.md">العربية</a> · <b>English</b> · <a href="docs/README.es.md">Español</a> · <a href="docs/README.fr.md">Français</a> · <a href="docs/README.zh.md">简体中文</a></p>

**Risha** is a small, quick browser written in Rust. It draws pages with the engine your system already has (WebView2 on Windows, WebKit on macOS and Linux), so it does not bring a second copy of Chromium with it. The name is Arabic for *feather*.

<p align="center"><img src="docs/images/newtab-en.webp" width="100%" alt=""></p>

<p align="center"><img src="docs/images/line-smoke.webp" width="100%" alt=""></p>

## What it does

| | |
|---|---|
| **Blocks ads** | With [adblock-rust](https://github.com/brave/adblock-rust), the library Brave uses, plus the uBlock Origin scripts that keep sites from noticing. You can pause it for a single site. |
| **Stops trackers** | Always on, for every site. Only the settings can turn it off. |
| **Rests what you leave** | A tab you left freezes after 30 seconds and gives its memory back to the system. After 5 minutes its page is let go, unless you typed something or a video is playing (Windows). |
| **Brings your things** | Bookmarks and history from Chrome, Edge, Brave, Firefox, Opera, Vivaldi and more with one press. Passwords come over with the CSV file any browser can export. |
| **Runs Chrome extensions** | From a `.crx` or `.zip` file or a folder, without the store. |
| **Speaks five languages** | Arabic, English, Spanish, French and Chinese, chosen at the very first start. |
| **Shows what it blocked** | How many ads and trackers, day by day, and who sent the most (Windows). |
| **Has a trial version** | It keeps nothing: everything is gone when you close it. |

<p align="center"><img src="docs/images/settings-en.webp" width="100%" alt=""></p>

<sub>The numbers in the pictures are examples.</sub>

<p align="center"><img src="docs/images/line-champagne.webp" width="100%" alt=""></p>

## Six themes

<table>
<tr><td><img src="docs/images/theme-champagne.webp" alt="Champagne"></td><td><img src="docs/images/theme-silver.webp" alt="Silver"></td></tr>
<tr><td><img src="docs/images/theme-sage.webp" alt="Sage"></td><td><img src="docs/images/theme-rose.webp" alt="Rose"></td></tr>
</table>

<p align="center">Smoke · Pearl · Silver · Champagne · Sage · Rose</p>

<p align="center"><img src="docs/images/line-silver.webp" width="100%" alt=""></p>

## How light is it?

Four sites open (Wikipedia, The Verge, YouTube, CNN), one computer, a new Brave profile beside it.

| | Risha | Brave |
|---|---|---|
| Start | 0.64 s | 0.39 s |
| Memory, nothing open | 132 MB | 104 MB |
| Memory, four sites just opened | 1,017 MB | 1,162 MB |
| Memory, a minute later | 749 MB | 1,107 MB |

<sub>RAM held by all processes, average of two rounds on Windows 11 on 25 December 2026. The drop after a minute is the memory of frozen tabs, which Risha hands back to Windows. Your sites will give other numbers.</sub>

<p align="center"><img src="docs/images/line-sage.webp" width="100%" alt=""></p>

## Download

| System | Files | State |
|---|---|---|
| Windows 10 / 11 (x64) | [`Risha-windows-x64.exe`](https://github.com/RishaBrowser/RishaBrowser/releases/latest/download/Risha-windows-x64.exe) · [`Risha-Trial-windows-x64.exe`](https://github.com/RishaBrowser/RishaBrowser/releases/latest/download/Risha-Trial-windows-x64.exe) | Tested |
| macOS (Apple Silicon, Intel) | [`Risha-macos.zip`](https://github.com/RishaBrowser/RishaBrowser/releases/latest/download/Risha-macos.zip) | On Intel: built and started automatically. On Apple Silicon: built, not yet started. Not yet used by a person |
| Linux (x64) | [`Risha-linux-x64.tar.gz`](https://github.com/RishaBrowser/RishaBrowser/releases/latest/download/Risha-linux-x64.tar.gz) | Built and started automatically, not yet used by a person |

The files are not signed with a paid certificate, so Windows SmartScreen and macOS will ask before the first start. On macOS, allow it under *System Settings → Privacy & Security*. On Linux you need WebKitGTK 4.1.

<p align="center"><img src="docs/images/line-rose.webp" width="100%" alt=""></p>

## Good to know

- It is young. Keep your bank and your most important accounts in the browser you already trust.
- Open sign-ins (cookies) are not moved from other browsers.
- Extensions do not update themselves. On macOS they need version 15.4 or newer, and on Linux only the part that changes pages runs.
- The very first start on macOS and Linux prepares the blocking lists, so the first page waits about ten seconds. The trial keeps nothing, so there it happens at every start.
- The window, the tabs and the blocking are Rust. The page engine and its JavaScript are those of your system.

<p align="center"><img src="docs/images/line-pearl.webp" width="100%" alt=""></p>

## Build it yourself

You need [Rust](https://rustup.rs). On Linux also `libwebkit2gtk-4.1-dev` and `libdbus-1-dev`.

```sh
git clone https://github.com/RishaBrowser/RishaBrowser
cd RishaBrowser
cargo build --profile dist                   # Risha
cargo build --profile dist --features trial  # Risha Trial
```

<p align="center"><img src="docs/images/line-smoke.webp" width="100%" alt=""></p>

## Licence and thanks

Risha is free software under the [GNU GPL v3](LICENSE). It stands on the work of others: [EasyList and EasyPrivacy](https://easylist.to), [uBlock Origin](https://github.com/uBlockOrigin/uAssets), [adblock-rust](https://github.com/brave/adblock-rust), [wry and tao](https://github.com/tauri-apps), and the font [Baloo Bhaijaan 2](https://github.com/EkType/Baloo2). The details are in [THIRD-PARTY.md](THIRD-PARTY.md).
