# What Risha is built on

Risha itself is licensed under the [GNU GPL v3](LICENSE). It contains the work of others, under their own licences.

| Part | Where | Licence |
|---|---|---|
| [EasyList, EasyPrivacy](https://easylist.to/pages/licence.html) | `lists/ads.*`, `lists/trackers.*` | GPL v3 or CC BY-SA 3.0, or later |
| [uBlock Origin filters](https://github.com/uBlockOrigin/uAssets/blob/master/LICENSE) | `lists/ads.*`, `lists/trackers.*` | GPL v3 |
| [uBlock Origin scriptlets and stand-ins](https://github.com/gorhill/uBlock/blob/master/LICENSE.txt) | `lists/resources.json` | GPL v3 |
| [Liste AR](https://easylist-downloads.adblockplus.org/Liste_AR.txt) | `lists/ads.*` | as published by its authors |
| [adblock-rust](https://github.com/brave/adblock-rust) | built in | MPL 2.0 |
| [Servo's selectors and cssparser](https://github.com/servo/stylo) | built in | MPL 2.0 |
| [wry](https://github.com/tauri-apps/wry), [tao](https://github.com/tauri-apps/tao) | built in | MIT or Apache 2.0 |
| [SQLite](https://sqlite.org/copyright.html) | built in | public domain |
| [Baloo Bhaijaan 2](https://github.com/EkType/Baloo2) | `assets/font` | [SIL OFL 1.1](assets/font/OFL.txt) |

The other Rust packages, listed in `Cargo.lock`, are under MIT, Apache 2.0, BSD, Zlib, Unlicense or Unicode terms.
The addresses the lists come from are in `lists/sources.txt`; Risha fetches fresh copies from there by itself.

Names of other browsers and sites belong to their owners. Risha is not connected with any of them.
