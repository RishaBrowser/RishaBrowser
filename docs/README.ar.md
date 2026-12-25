<p align="center"><img src="images/banner-ar.webp" width="100%" alt="ريشة"></p>

<p align="center"><b>العربية</b> · <a href="../README.md">English</a> · <a href="README.es.md">Español</a> · <a href="README.fr.md">Français</a> · <a href="README.zh.md">简体中文</a></p>

<div dir="rtl">

**ريشة** متصفح صغير وسريع مكتوب بلغة Rust. يعرض الصفحات بالمحرك الموجود أصلًا في جهازك (WebView2 على Windows، وWebKit على macOS وLinux)، فما يجيب معه نسخة ثانية من Chromium.

<p align="center"><img src="images/newtab-ar.webp" width="100%" alt=""></p>

<p align="center"><img src="images/line-smoke.webp" width="100%" alt=""></p>

## وش يسوي؟

| | |
|---|---|
| **يحجب الإعلانات** | بمكتبة [adblock-rust](https://github.com/brave/adblock-rust) اللي يستخدمها Brave، ومعها سكربتات uBlock Origin اللي تصعّب على المواقع تقفطه. وتقدر توقفه لموقع واحد. |
| **يمنع المتتبعات** | شغال دايم في كل المواقع، وما ينطفي إلا من الإعدادات. |
| **يريّح اللي تتركه** | التبويب اللي تتركه يتجمد بعد 30 ثانية ويرجّع رامه للنظام. وبعد 5 دقايق تتفضى صفحته، إلا إذا كتبت فيها شي أو فيها فيديو شغال (Windows). |
| **ينقل أغراضك** | المفضلة والسجل من Chrome وEdge وBrave وFirefox وOpera وVivaldi وغيرها بضغطة. وكلمات المرور بملف CSV يطلّعه أي متصفح. |
| **يشغّل إضافات Chrome** | من ملف `.crx` أو `.zip` أو من مجلد، بدون المتجر. |
| **يتكلم خمس لغات** | العربي والإنجليزي والإسباني والفرنسي والصيني، وتختارها أول ما تفتحه. |
| **يوريك وش حجب** | كم إعلان وكم متتبع، يوم بيوم، ومين أكثر واحد (Windows). |
| **له نسخة تجربة** | ما تحفظ شي: كل شي ينمسح إذا قفلتها. |

<p align="center"><img src="images/settings-ar.webp" width="100%" alt=""></p>

<sub>الأرقام اللي في الصور أمثلة.</sub>

<p align="center"><img src="images/line-champagne.webp" width="100%" alt=""></p>

## ست ثيمات

<table>
<tr><td><img src="images/theme-champagne.webp" alt="Champagne"></td><td><img src="images/theme-silver.webp" alt="Silver"></td></tr>
<tr><td><img src="images/theme-sage.webp" alt="Sage"></td><td><img src="images/theme-rose.webp" alt="Rose"></td></tr>
</table>

<p align="center">Smoke · Pearl · Silver · Champagne · Sage · Rose</p>

<p align="center"><img src="images/line-silver.webp" width="100%" alt=""></p>

## كم هو خفيف؟

أربع مواقع مفتوحة (Wikipedia وThe Verge وYouTube وCNN) على نفس الجهاز، وجنبه Brave ببروفايل جديد.

| | ريشة | Brave |
|---|---|---|
| التشغيل | 0.64 s | 0.39 s |
| الرام وهو فاضي | 132 MB | 104 MB |
| الرام أول ما انفتحت المواقع الأربعة | 1,017 MB | 1,162 MB |
| الرام بعد دقيقة | 749 MB | 1,107 MB |

<sub>الرام اللي تمسكه كل العمليات، متوسط جولتين على Windows 11 بتاريخ 25 ديسمبر 2026. النزول بعد دقيقة هو رام التبويبات المتجمدة اللي ترجّعه ريشة لـ Windows. أرقامك بتختلف حسب مواقعك.</sub>

<p align="center"><img src="images/line-sage.webp" width="100%" alt=""></p>

## التحميل

| النظام | الملفات | الحالة |
|---|---|---|
| Windows 10 / 11 (x64) | [`Risha-windows-x64.exe`](https://github.com/RishaBrowser/RishaBrowser/releases/latest/download/Risha-windows-x64.exe) · [`Risha-Trial-windows-x64.exe`](https://github.com/RishaBrowser/RishaBrowser/releases/latest/download/Risha-Trial-windows-x64.exe) | مجرّب |
| macOS (Apple Silicon, Intel) | [`Risha-macos.zip`](https://github.com/RishaBrowser/RishaBrowser/releases/latest/download/Risha-macos.zip) | على Intel ينبني ويشتغل في فحص آلي، وعلى Apple Silicon ينبني بس ما اشتغل للحين. وما استخدمه شخص للحين |
| Linux (x64) | [`Risha-linux-x64.tar.gz`](https://github.com/RishaBrowser/RishaBrowser/releases/latest/download/Risha-linux-x64.tar.gz) | ينبني ويشتغل في فحص آلي، وما استخدمه شخص للحين |

الملفات ما عليها توقيع مدفوع، فـ Windows SmartScreen وmacOS بيسألونك قبل أول تشغيل. على macOS اسمح له من *إعدادات النظام ← الخصوصية والأمان*. وعلى Linux تحتاج WebKitGTK 4.1.

<p align="center"><img src="images/line-rose.webp" width="100%" alt=""></p>

## أشياء تعرفها

- المتصفح جديد. خلّ البنك وحساباتك المهمة على المتصفح اللي تثق فيه.
- جلسات الدخول المفتوحة (الكوكيز) ما تنتقل من المتصفحات الثانية.
- الإضافات ما تتحدث لحالها. على macOS تحتاج إصدار 15.4 أو أحدث، وعلى Linux يشتغل منها الجزء اللي يغيّر الصفحات بس.
- أول تشغيل على macOS وLinux يجهّز قوائم الحجب، فأول صفحة تنتظر حوالي 10 ثواني. ونسخة التجربة ما تحفظ شي، فيصير معها كل مرة.
- النافذة والتبويبات والحجب مكتوبة بـ Rust. أما محرك الصفحات وJavaScript فهو حق نظامك.

<p align="center"><img src="images/line-pearl.webp" width="100%" alt=""></p>

## ابنه بنفسك

تحتاج [Rust](https://rustup.rs). وعلى Linux تحتاج بعد `libwebkit2gtk-4.1-dev` و`libdbus-1-dev`.

```sh
git clone https://github.com/RishaBrowser/RishaBrowser
cd RishaBrowser
cargo build --profile dist                   # Risha
cargo build --profile dist --features trial  # Risha Trial
```

<p align="center"><img src="images/line-smoke.webp" width="100%" alt=""></p>

## الرخصة والشكر

ريشة برنامج حر برخصة [GNU GPL v3](../LICENSE). وقايم على شغل ناس ثانين: [EasyList وEasyPrivacy](https://easylist.to) و[uBlock Origin](https://github.com/uBlockOrigin/uAssets) و[adblock-rust](https://github.com/brave/adblock-rust) و[wry وtao](https://github.com/tauri-apps) وخط [Baloo Bhaijaan 2](https://github.com/EkType/Baloo2). التفاصيل في [THIRD-PARTY.md](../THIRD-PARTY.md).

</div>
