<p align="center"><img src="images/banner-fr.webp" width="100%" alt="Risha"></p>

<p align="center"><a href="README.ar.md">العربية</a> · <a href="../README.md">English</a> · <a href="README.es.md">Español</a> · <b>Français</b> · <a href="README.zh.md">简体中文</a></p>

**Risha** est un petit navigateur rapide écrit en Rust. Il affiche les pages avec le moteur déjà présent sur votre système (WebView2 sous Windows, WebKit sous macOS et Linux) et n’apporte donc pas une seconde copie de Chromium. Son nom veut dire *plume* en arabe.

<p align="center"><img src="images/newtab-fr.webp" width="100%" alt=""></p>

<p align="center"><img src="images/line-smoke.webp" width="100%" alt=""></p>

## Ce qu’il fait

| | |
|---|---|
| **Bloque les pubs** | Avec [adblock-rust](https://github.com/brave/adblock-rust), la bibliothèque de Brave, et les scripts d’uBlock Origin qui évitent que les sites le remarquent. Vous pouvez le suspendre pour un seul site. |
| **Arrête les traqueurs** | Toujours actif, sur tous les sites. Seuls les réglages peuvent le désactiver. |
| **Met au repos ce que vous quittez** | Un onglet quitté se fige après 30 secondes et rend sa mémoire au système. Après 5 minutes, sa page est libérée, sauf si vous y avez écrit ou si une vidéo est en cours (Windows). |
| **Reprend vos affaires** | Favoris et historique de Chrome, Edge, Brave, Firefox, Opera, Vivaldi et d’autres en un clic. Les mots de passe arrivent par le fichier CSV que tout navigateur sait exporter. |
| **Accepte les extensions Chrome** | Depuis un fichier `.crx` ou `.zip` ou un dossier, sans la boutique. |
| **Parle cinq langues** | Arabe, anglais, espagnol, français et chinois, au choix dès le premier lancement. |
| **Montre ce qu’il a bloqué** | Combien de pubs et de traqueurs, jour après jour, et qui en a envoyé le plus (Windows). |
| **Existe en version d’essai** | Elle ne garde rien : tout disparaît à la fermeture. |

<p align="center"><img src="images/settings-fr.webp" width="100%" alt=""></p>

<sub>Les chiffres des images sont des exemples.</sub>

<p align="center"><img src="images/line-champagne.webp" width="100%" alt=""></p>

## Six thèmes

<table>
<tr><td><img src="images/theme-champagne.webp" alt="Champagne"></td><td><img src="images/theme-silver.webp" alt="Silver"></td></tr>
<tr><td><img src="images/theme-sage.webp" alt="Sage"></td><td><img src="images/theme-rose.webp" alt="Rose"></td></tr>
</table>

<p align="center">Smoke · Pearl · Silver · Champagne · Sage · Rose</p>

<p align="center"><img src="images/line-silver.webp" width="100%" alt=""></p>

## Est-il vraiment léger ?

Quatre sites ouverts (Wikipedia, The Verge, YouTube, CNN), le même ordinateur, et un profil Brave neuf à côté.

| | Risha | Brave |
|---|---|---|
| Démarrage | 0.64 s | 0.39 s |
| Mémoire, rien d’ouvert | 132 MB | 104 MB |
| Mémoire, quatre sites tout juste ouverts | 1,017 MB | 1,162 MB |
| Mémoire, une minute plus tard | 749 MB | 1,107 MB |

<sub>RAM occupée par tous les processus, moyenne de deux séries sous Windows 11 le 25 décembre 2026. La baisse après une minute est la mémoire des onglets figés, que Risha rend à Windows. Vos sites donneront d’autres chiffres.</sub>

<p align="center"><img src="images/line-sage.webp" width="100%" alt=""></p>

## Télécharger

| Système | Fichiers | État |
|---|---|---|
| Windows 10 / 11 (x64) | [`Risha-windows-x64.exe`](https://github.com/RishaBrowser/RishaBrowser/releases/latest/download/Risha-windows-x64.exe) · [`Risha-Trial-windows-x64.exe`](https://github.com/RishaBrowser/RishaBrowser/releases/latest/download/Risha-Trial-windows-x64.exe) | Testé |
| macOS (Apple Silicon, Intel) | [`Risha-macos.zip`](https://github.com/RishaBrowser/RishaBrowser/releases/latest/download/Risha-macos.zip) | Sur Intel : compilé et lancé par un test automatique. Sur Apple Silicon : compilé, pas encore lancé. Pas encore utilisé par une personne |
| Linux (x64) | [`Risha-linux-x64.tar.gz`](https://github.com/RishaBrowser/RishaBrowser/releases/latest/download/Risha-linux-x64.tar.gz) | Compilé et lancé par un test automatique, pas encore utilisé par une personne |

Les fichiers ne portent pas de signature payante : Windows SmartScreen et macOS poseront une question avant le premier lancement. Sous macOS, autorisez-le dans *Réglages Système → Confidentialité et sécurité*. Sous Linux, il faut WebKitGTK 4.1.

<p align="center"><img src="images/line-rose.webp" width="100%" alt=""></p>

## Bon à savoir

- Il est jeune. Gardez votre banque et vos comptes les plus importants dans le navigateur auquel vous faites déjà confiance.
- Les sessions ouvertes (cookies) ne sont pas reprises des autres navigateurs.
- Les extensions ne se mettent pas à jour seules. Sous macOS, il leur faut la version 15.4 ou plus récente ; sous Linux, seule la partie qui modifie les pages fonctionne.
- Sous macOS et Linux, le tout premier démarrage prépare les listes de blocage : la première page attend donc une dizaine de secondes. La version d’essai ne garde rien, cela s’y produit donc à chaque démarrage.
- La fenêtre, les onglets et le blocage sont en Rust. Le moteur des pages et son JavaScript sont ceux de votre système.

<p align="center"><img src="images/line-pearl.webp" width="100%" alt=""></p>

## Le compiler vous-même

Il vous faut [Rust](https://rustup.rs). Sous Linux, aussi `libwebkit2gtk-4.1-dev` et `libdbus-1-dev`.

```sh
git clone https://github.com/RishaBrowser/RishaBrowser
cd RishaBrowser
cargo build --profile dist                   # Risha
cargo build --profile dist --features trial  # Risha Trial
```

<p align="center"><img src="images/line-smoke.webp" width="100%" alt=""></p>

## Licence et remerciements

Risha est un logiciel libre sous [GNU GPL v3](../LICENSE). Il repose sur le travail d’autres : [EasyList et EasyPrivacy](https://easylist.to), [uBlock Origin](https://github.com/uBlockOrigin/uAssets), [adblock-rust](https://github.com/brave/adblock-rust), [wry et tao](https://github.com/tauri-apps) et la police [Baloo Bhaijaan 2](https://github.com/EkType/Baloo2). Les détails sont dans [THIRD-PARTY.md](../THIRD-PARTY.md).
