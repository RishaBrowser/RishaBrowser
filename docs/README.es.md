<p align="center"><img src="images/banner-es.webp" width="100%" alt="Risha"></p>

<p align="center"><a href="README.ar.md">العربية</a> · <a href="../README.md">English</a> · <b>Español</b> · <a href="README.fr.md">Français</a> · <a href="README.zh.md">简体中文</a></p>

**Risha** es un navegador pequeño y rápido escrito en Rust. Muestra las páginas con el motor que ya tiene tu sistema (WebView2 en Windows, WebKit en macOS y Linux), así que no trae consigo otra copia de Chromium. Su nombre significa *pluma* en árabe.

<p align="center"><img src="images/newtab-es.webp" width="100%" alt=""></p>

<p align="center"><img src="images/line-smoke.webp" width="100%" alt=""></p>

## Qué hace

| | |
|---|---|
| **Bloquea anuncios** | Con [adblock-rust](https://github.com/brave/adblock-rust), la biblioteca que usa Brave, y los scripts de uBlock Origin que evitan que los sitios lo noten. Puedes pausarlo en un solo sitio. |
| **Detiene rastreadores** | Siempre activo, en todos los sitios. Solo se desactiva desde los ajustes. |
| **Deja descansar lo que no usas** | Una pestaña abandonada se congela a los 30 segundos y devuelve su memoria al sistema. A los 5 minutos se libera su página, salvo que hayas escrito algo o haya un vídeo en marcha (Windows). |
| **Trae tus cosas** | Marcadores e historial de Chrome, Edge, Brave, Firefox, Opera, Vivaldi y más con un clic. Las contraseñas llegan con el archivo CSV que exporta cualquier navegador. |
| **Usa extensiones de Chrome** | Desde un archivo `.crx` o `.zip` o una carpeta, sin la tienda. |
| **Habla cinco idiomas** | Árabe, inglés, español, francés y chino, a elegir en el primer inicio. |
| **Muestra lo que bloqueó** | Cuántos anuncios y rastreadores, día a día, y quién envió más (Windows). |
| **Tiene versión de prueba** | No guarda nada: todo desaparece al cerrarla. |

<p align="center"><img src="images/settings-es.webp" width="100%" alt=""></p>

<sub>Los números de las imágenes son ejemplos.</sub>

<p align="center"><img src="images/line-champagne.webp" width="100%" alt=""></p>

## Seis temas

<table>
<tr><td><img src="images/theme-champagne.webp" alt="Champagne"></td><td><img src="images/theme-silver.webp" alt="Silver"></td></tr>
<tr><td><img src="images/theme-sage.webp" alt="Sage"></td><td><img src="images/theme-rose.webp" alt="Rose"></td></tr>
</table>

<p align="center">Smoke · Pearl · Silver · Champagne · Sage · Rose</p>

<p align="center"><img src="images/line-silver.webp" width="100%" alt=""></p>

## ¿Cómo es de ligero?

Cuatro sitios abiertos (Wikipedia, The Verge, YouTube, CNN), el mismo equipo y un perfil nuevo de Brave al lado.

| | Risha | Brave |
|---|---|---|
| Inicio | 0.64 s | 0.39 s |
| Memoria, sin nada abierto | 132 MB | 104 MB |
| Memoria, cuatro sitios recién abiertos | 1,017 MB | 1,162 MB |
| Memoria, un minuto después | 749 MB | 1,107 MB |

<sub>RAM que ocupan todos los procesos, media de dos rondas en Windows 11 el 25 de diciembre de 2026. La bajada tras un minuto es la memoria de las pestañas congeladas, que Risha devuelve a Windows. Con tus sitios saldrán otros números.</sub>

<p align="center"><img src="images/line-sage.webp" width="100%" alt=""></p>

## Descargar

| Sistema | Archivos | Estado |
|---|---|---|
| Windows 10 / 11 (x64) | [`Risha-windows-x64.exe`](https://github.com/RishaBrowser/RishaBrowser/releases/latest/download/Risha-windows-x64.exe) · [`Risha-Trial-windows-x64.exe`](https://github.com/RishaBrowser/RishaBrowser/releases/latest/download/Risha-Trial-windows-x64.exe) | Probado |
| macOS (Apple Silicon, Intel) | [`Risha-macos.zip`](https://github.com/RishaBrowser/RishaBrowser/releases/latest/download/Risha-macos.zip) | En Intel: se compila y arranca en una prueba automática. En Apple Silicon: se compila, pero aún no se ha arrancado. Aún no lo ha usado una persona |
| Linux (x64) | [`Risha-linux-x64.tar.gz`](https://github.com/RishaBrowser/RishaBrowser/releases/latest/download/Risha-linux-x64.tar.gz) | Se compila y arranca en una prueba automática; aún no lo ha usado una persona |

Los archivos no llevan una firma de pago, así que Windows SmartScreen y macOS preguntarán antes del primer inicio. En macOS, permítelo en *Ajustes del Sistema → Privacidad y seguridad*. En Linux necesitas WebKitGTK 4.1.

<p align="center"><img src="images/line-rose.webp" width="100%" alt=""></p>

## Conviene saber

- Es joven. Deja el banco y tus cuentas más importantes en el navegador en el que ya confías.
- Las sesiones abiertas (cookies) no se traen de otros navegadores.
- Las extensiones no se actualizan solas. En macOS necesitan la versión 15.4 o posterior, y en Linux solo funciona la parte que modifica las páginas.
- En macOS y Linux, el primer arranque prepara las listas de bloqueo, así que la primera página espera unos diez segundos. La versión de prueba no guarda nada, por lo que allí ocurre en cada arranque.
- La ventana, las pestañas y el bloqueo son Rust. El motor de las páginas y su JavaScript son los de tu sistema.

<p align="center"><img src="images/line-pearl.webp" width="100%" alt=""></p>

## Compílalo tú

Necesitas [Rust](https://rustup.rs). En Linux, además, `libwebkit2gtk-4.1-dev` y `libdbus-1-dev`.

```sh
git clone https://github.com/RishaBrowser/RishaBrowser
cd RishaBrowser
cargo build --profile dist                   # Risha
cargo build --profile dist --features trial  # Risha Trial
```

<p align="center"><img src="images/line-smoke.webp" width="100%" alt=""></p>

## Licencia y agradecimientos

Risha es software libre bajo la [GNU GPL v3](../LICENSE). Se apoya en el trabajo de otros: [EasyList y EasyPrivacy](https://easylist.to), [uBlock Origin](https://github.com/uBlockOrigin/uAssets), [adblock-rust](https://github.com/brave/adblock-rust), [wry y tao](https://github.com/tauri-apps) y la fuente [Baloo Bhaijaan 2](https://github.com/EkType/Baloo2). Los detalles están en [THIRD-PARTY.md](../THIRD-PARTY.md).
