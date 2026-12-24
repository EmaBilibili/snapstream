# SnapStream

> Descargador multimedia y gestor de música multiplataforma, ligero y de código abierto para **Linux**, **Windows** y **Android**.

SnapStream permite inspeccionar enlaces, buscar música, gestionar colas de descarga con progreso en tiempo real y enviar órdenes remotas a tu equipo principal vía **LAN** o **Tailscale** con autenticación por token Bearer.

---

## Características

- **Escritorio multiplataforma y modo daemon `--headless`**: Empaquetado con Tauri v2 para Linux (`.AppImage`, `.deb`, `.rpm` y AUR) y Windows (`.exe` NSIS, `.msi`), con **instancia única**, **inicio automático minimizado en bandeja**, **notificaciones nativas** al completar descargas en segundo plano y modo servidor **`--headless`** sin interfaz gráfica (incluye unidad `systemd --user` lista para servidores/NAS).
- **Cliente remoto LAN / Tailscale, escáner QR y seguridad en `:48792`**: Servidor HTTP integrado en el equipo principal (puerto `48792`) protegido con `Authorization: Bearer <token>`, **límite de tasa por IP** contra fuerza bruta y tope de conexiones concurrentes. Emparejamiento instantáneo mediante **escáner QR con cámara** (con respaldo por captura/foto), enlace profundo **`snapstream://pair`** y **carpetas remotas separadas** para audio y video/imagen.
- **Android Share Target y compilación APK (arm64-v8a)**: Integración nativa con el menú **"Compartir -> SnapStream"** desde YouTube, YT Music, Spotify, TikTok, Instagram y navegadores para enviar descargas al PC en 1 toque (con envío automático opcional), además de deep links `snapstream://pair` y pipeline en GitHub Actions para generar y firmar el APK.
- **Resolución real de Spotify y Apple Music + letras sincronizadas `.lrc`**: Convierte enlaces de canciones, álbumes y playlists de **Spotify** y **Apple Music** a pistas descargables con metadatos limpios, descarga automáticamente **letras sincronizadas `.lrc` vía LRCLIB** junto al audio (compatible con Navidrome), recorta **carátulas cuadradas 1:1** y limpia etiquetas de ruido (`- Topic`).
- **Sidecar `yt-dlp` verificado e instalación automática de FFmpeg en Windows**: Descarga el binario independiente `yt-dlp_linux` / `yt-dlp.exe` con verificación **SHA-256** (tanto en build como en actualizaciones desde la app) e incluye **instalador de `ffmpeg`/`ffprobe` en 1 clic** para Windows desde la barra lateral.
- **Gestión avanzada de cola y flujo por lotes**: Soporte para **pegado por lotes multi-URL**, **arrastrar y soltar URLs**, **selección individual de pistas en playlists**, botón **"Reintentar errores"** en bloque, progreso en tiempo real (incluyendo descargas recibidas de clientes remotos), cancelación de árboles de procesos y detección de duplicados en tu biblioteca.
- **Descubrir y Radar de lanzamientos**: Explora **Tendencias de Argentina** (país configurable), **Éxitos Globales** y **Playlists famosas**, junto a un **Radar automático** de nuevos lanzamientos de los artistas de tu biblioteca (con seguimiento y silenciado manual). Cruza cada pista y álbum contra tu biblioteca local del PC y funciona también de forma remota desde **Android**.
- **Watchlist de playlists**: Monitoreo periódico opcional de playlists (YouTube, Spotify y Apple Music) en segundo plano para descargar automáticamente solo las pistas nuevas sin duplicados.
- **Control fino de descargas y biblioteca limpia**: Editor de metadatos pre-descarga (`Artista / Título / Álbum`), organización opcional en subcarpetas `Artista/Álbum` (opt-in para mantener intacta la biblioteca plana), concurrencia configurable (`1–5`), límite de velocidad (`--limit-rate`), normalización **ReplayGain** no destructiva vía `rsgain` (opt-in) e **inspector/limpiador seguro de biblioteca** (artefactos y duplicados con protección absoluta de listas `.m3u8`).
- **Actualizaciones**: Soporte para `tauri-plugin-updater` con firmas verificadas y fallback directo a los binarios de GitHub Releases.

---

## Requisitos en tiempo de ejecución

- **Linux**:
  - `ffmpeg` (necesario para convertir/fusionar audio MP3/M4A/FLAC/OPUS/WAV y video con carátulas e ID3).
  - `webkit2gtk-4.1` y `gtk3` (si instalas `.deb` o desde AUR).
  - Opcional: `libayatana-appindicator` para el icono en la bandeja del sistema.
- **Windows**:
  - `ffmpeg` y `ffprobe`: pueden instalarse automáticamente en 1 clic desde la app (**Instalar FFmpeg** en la barra lateral) o manualmente en el `PATH` (`winget install Gyan.FFmpeg`).
  - WebView2 Runtime (el instalador NSIS/MSI descarga el bootstrapper automáticamente si falta).
- **`yt-dlp`**:
  - Se empaqueta como sidecar independiente en los releases oficiales y también puede actualizarse en caliente desde la app con verificación SHA-256 (`<app_data_dir>/bin/yt-dlp[.exe]`). Si existe en el `PATH` del sistema, actúa como respaldo.
- **`rsgain`** *(opcional)*:
  - Necesario únicamente si activas la normalización **ReplayGain** no destructiva (opt-in); si no está en el `PATH`, las descargas continúan normalmente sin error.

---

## Modo Remoto (LAN / Tailscale) y Servidor Headless

1. Abre **SnapStream** en tu PC principal. El servidor HTTP local arranca automáticamente en `0.0.0.0:48792`.
2. Abre el modal **Servidor Remoto** en la barra lateral para ver tus direcciones IP detectadas (`LAN`, `Tailscale`, otras), configurar las **carpetas remotas separadas** (audio y video/imagen), activar **letras `.lrc` (LRCLIB)** y **notificaciones al minimizar**, mostrar el **código QR** o copiar el **enlace de emparejamiento `snapstream://pair`** (o el **Token Bearer** por separado).
   - El token se persiste en `<app_data_dir>/server_token` y puede regenerarse en cualquier momento.
3. En otro equipo o en el APK de Android, abre **Configurar Remoto** y usa **Escanear QR** (cámara en vivo o foto), pega el **enlace de emparejamiento** `snapstream://pair` (o ábrelo directamente como deep link en Android), pulsa **Probar conexión** y guarda.
4. Todas las rutas `/api/*` (excepto `GET /api/ping`) requieren `Authorization: Bearer <token>` y aplican limitación de tasa por IP ante intentos fallidos (`429 Too Many Requests`).

### Ejecutar en modo `--headless` (Linux / servidor sin GUI)

Puedes iniciar solo el servidor remoto `:48792` sin abrir ventana ni requerir entorno gráfico:

```bash
snapstream --headless
```

Se incluye una unidad de usuario en [`packaging/systemd/snapstream-headless.service`](packaging/systemd/snapstream-headless.service):

```bash
mkdir -p ~/.config/systemd/user
cp packaging/systemd/snapstream-headless.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now snapstream-headless.service
```

> Para una descripción técnica completa de la arquitectura, módulos, contrato IPC y API HTTP, consulta [docs/architecture.md](docs/architecture.md).

---

## Instalación en Arch Linux (AUR)

Los archivos del paquete `snapstream-bin` se encuentran en [`aur-package/`](aur-package/):

```bash
cd aur-package
makepkg -si
```

> Antes de publicar una nueva versión en AUR, actualiza `pkgver` y el `sha256sum` del `.AppImage` usando el archivo `SHA256SUMS` del release en GitHub.

---

## Desarrollo Local

### Requisitos previos

- [Rust](https://rustup.rs/) (stable)
- [Node.js](https://nodejs.org/) (20+)
- `ffmpeg` instalado en tu `PATH`
- Dependencias nativas de Tauri en Linux:
  ```bash
  # Arch Linux / CachyOS
  sudo pacman -S webkit2gtk-4.1 base-devel curl wget openssl gtk3 libayatana-appindicator ffmpeg

  # Ubuntu / Debian
  sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file libssl-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev ffmpeg
  ```

### Puesta en marcha

```bash
git clone https://github.com/EmaBilibili/snapstream.git
cd snapstream

npm install
npm run sidecars      # Descarga y verifica yt-dlp standalone en src-tauri/binaries/
npm run tauri dev
```

Puedes descargar un target específico para empaquetado con:

```bash
node scripts/fetch-sidecars.mjs --target x86_64-unknown-linux-gnu
node scripts/fetch-sidecars.mjs --target x86_64-pc-windows-msvc
# o ambos:
node scripts/fetch-sidecars.mjs --all
```

### Verificación y tests

```bash
npm run check
node scripts/patch-android-share.test.mjs
npm run build
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
```

---

## Compilación para Producción

```bash
npm run sidecars
npm run tauri build
```

Los instaladores y paquetes se generan en `src-tauri/target/release/bundle/`.

### Compilación Android (GitHub Actions)

El workflow `.github/workflows/android.yml` inicializa el proyecto Android de Tauri, aplica automáticamente el parche de Share Target / deep links (`scripts/patch-android-share.mjs`) y compila el APK para `arm64-v8a`. Para releases firmados en tags `v*`, configura estos secretos en el repositorio:

- `ANDROID_KEYSTORE_BASE64`: Keystore JKS/PKCS12 codificado en Base64.
- `ANDROID_KEYSTORE_PASSWORD`: Contraseña del keystore.
- `ANDROID_KEY_ALIAS`: Alias de la clave de firma.
- `ANDROID_KEY_PASSWORD`: Contraseña de la clave.

---

## Licencia

Distribuido bajo la licencia [MIT](LICENSE).
