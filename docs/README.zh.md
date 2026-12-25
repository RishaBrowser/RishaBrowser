<p align="center"><img src="images/banner-zh.webp" width="100%" alt="瑞莎"></p>

<p align="center"><a href="README.ar.md">العربية</a> · <a href="../README.md">English</a> · <a href="README.es.md">Español</a> · <a href="README.fr.md">Français</a> · <b>简体中文</b></p>

**瑞莎（Risha）** 是一款用 Rust 编写的小巧快速的浏览器。它使用系统自带的引擎显示网页（Windows 上是 WebView2，macOS 和 Linux 上是 WebKit），因此不会再带来一份 Chromium。Risha 在阿拉伯语中意为“羽毛”。

<p align="center"><img src="images/newtab-zh.webp" width="100%" alt=""></p>

<p align="center"><img src="images/line-smoke.webp" width="100%" alt=""></p>

## 它能做什么

| | |
|---|---|
| **屏蔽广告** | 使用 Brave 所用的 [adblock-rust](https://github.com/brave/adblock-rust) 库，并配合 uBlock Origin 的脚本，让网站难以察觉。也可以只对某个网站暂停。 |
| **阻止跟踪器** | 在所有网站上始终开启，只能在设置中关闭。 |
| **让闲置标签页休息** | 离开的标签页会在 30 秒后冻结，并把内存还给系统；5 分钟后释放页面，除非您输入过内容或正在播放视频（Windows）。 |
| **带上您的数据** | 一键导入 Chrome、Edge、Brave、Firefox、Opera、Vivaldi 等浏览器的书签和历史记录。密码可通过任何浏览器都能导出的 CSV 文件导入。 |
| **支持 Chrome 扩展** | 从 `.crx`、`.zip` 文件或文件夹安装，无需应用商店。 |
| **支持五种语言** | 阿拉伯语、英语、西班牙语、法语和中文，首次启动时即可选择。 |
| **显示屏蔽统计** | 每天屏蔽了多少广告和跟踪器，以及谁发送得最多（Windows）。 |
| **提供试用版** | 不保存任何内容：关闭后全部清除。 |

<p align="center"><img src="images/settings-zh.webp" width="100%" alt=""></p>

<sub>图片中的数字仅为示例。</sub>

<p align="center"><img src="images/line-champagne.webp" width="100%" alt=""></p>

## 六种主题

<table>
<tr><td><img src="images/theme-champagne.webp" alt="Champagne"></td><td><img src="images/theme-silver.webp" alt="Silver"></td></tr>
<tr><td><img src="images/theme-sage.webp" alt="Sage"></td><td><img src="images/theme-rose.webp" alt="Rose"></td></tr>
</table>

<p align="center">Smoke · Pearl · Silver · Champagne · Sage · Rose</p>

<p align="center"><img src="images/line-silver.webp" width="100%" alt=""></p>

## 到底有多轻？

同一台电脑，打开四个网站（Wikipedia、The Verge、YouTube、CNN），与全新配置的 Brave 对比。

| | 瑞莎 | Brave |
|---|---|---|
| 启动 | 0.64 s | 0.39 s |
| 内存（未打开网页） | 132 MB | 104 MB |
| 内存（刚打开四个网站） | 1,017 MB | 1,162 MB |
| 内存（一分钟后） | 749 MB | 1,107 MB |

<sub>所有进程实际占用的内存，2026 年 12 月 25 日在 Windows 11 上测量两轮的平均值。一分钟后的下降，来自瑞莎把已冻结标签页的内存还给 Windows。您访问的网站不同，结果也会不同。</sub>

<p align="center"><img src="images/line-sage.webp" width="100%" alt=""></p>

## 下载

| 系统 | 文件 | 状态 |
|---|---|---|
| Windows 10 / 11 (x64) | [`Risha-windows-x64.exe`](https://github.com/RishaBrowser/RishaBrowser/releases/latest/download/Risha-windows-x64.exe) · [`Risha-Trial-windows-x64.exe`](https://github.com/RishaBrowser/RishaBrowser/releases/latest/download/Risha-Trial-windows-x64.exe) | 已测试 |
| macOS (Apple Silicon, Intel) | [`Risha-macos.zip`](https://github.com/RishaBrowser/RishaBrowser/releases/latest/download/Risha-macos.zip) | Intel：已通过自动构建和启动检查。Apple Silicon：已构建，尚未启动过。尚无人实际使用 |
| Linux (x64) | [`Risha-linux-x64.tar.gz`](https://github.com/RishaBrowser/RishaBrowser/releases/latest/download/Risha-linux-x64.tar.gz) | 已通过自动构建和启动检查，尚无人实际使用 |

这些文件没有付费证书签名，因此 Windows SmartScreen 和 macOS 会在首次启动前询问。在 macOS 上，请在*系统设置 → 隐私与安全性*中允许。Linux 需要 WebKitGTK 4.1。

<p align="center"><img src="images/line-rose.webp" width="100%" alt=""></p>

## 使用须知

- 它还很年轻。网银和最重要的账号请继续使用您信任的浏览器。
- 不会从其他浏览器迁移已登录的会话（Cookie）。
- 扩展不会自动更新。在 macOS 上需要 15.4 或更高版本；在 Linux 上只有修改网页的部分可以运行。
- 在 macOS 和 Linux 上，首次启动需要准备拦截列表，因此第一个网页要等待约十秒。试用版不保存任何内容，所以每次启动都会如此。
- 窗口、标签页和屏蔽功能由 Rust 编写，网页引擎及其 JavaScript 则来自您的系统。

<p align="center"><img src="images/line-pearl.webp" width="100%" alt=""></p>

## 自行构建

您需要 [Rust](https://rustup.rs)。在 Linux 上还需要 `libwebkit2gtk-4.1-dev` 和 `libdbus-1-dev`。

```sh
git clone https://github.com/RishaBrowser/RishaBrowser
cd RishaBrowser
cargo build --profile dist                   # Risha
cargo build --profile dist --features trial  # Risha Trial
```

<p align="center"><img src="images/line-smoke.webp" width="100%" alt=""></p>

## 许可证与致谢

瑞莎是基于 [GNU GPL v3](../LICENSE) 的自由软件，并建立在他人的成果之上：[EasyList 和 EasyPrivacy](https://easylist.to)、[uBlock Origin](https://github.com/uBlockOrigin/uAssets)、[adblock-rust](https://github.com/brave/adblock-rust)、[wry 和 tao](https://github.com/tauri-apps)，以及字体 [Baloo Bhaijaan 2](https://github.com/EkType/Baloo2)。详情见 [THIRD-PARTY.md](../THIRD-PARTY.md)。
