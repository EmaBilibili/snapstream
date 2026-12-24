# SnapStream

> Descargador multimedia y gestor de música multiplataforma, ligero y de código abierto para **Linux**, **Windows** y **Android**.

SnapStream permite inspeccionar enlaces, buscar música, gestionar colas de descarga con progreso en tiempo real y enviar órdenes remotas a tu equipo principal vía **LAN** o **Tailscale** con autenticación por token Bearer.

---

## Características

- **Escritorio multiplataforma**: Empaquetado con Tauri v2 para Linux (`.AppImage`, `.deb`, `.rpm` y AUR) y Windows (`.exe` NSIS, `.msi`), con **instancia única** e **inicio automático minimizado en bandeja**.
- **Cliente remoto LAN / Tailscale y emparejamiento QR/URI**: Servidor HTTP integrado en el equipo principal (puerto `48792`) protegido con `Authorization: Bearer <token>`, **emparejamiento mediante código QR o enlace `snapstream://pair`** y **carpetas remotas separadas** para audio y video/imagen. Permite inspeccionar URLs, buscar música, comprobar duplicados y encolar/cancelar descargas desde el móvil u otro PC.
- **Compilación Android (arm64-v8a)**: Pipeline en GitHub Actions para generar y firmar el APK usando secretos persistentes.
- **Sidecar `yt-dlp` empaquetado, carátulas 1:1 y metadatos limpios**: Descarga el binario independiente `yt-dlp_linux` / `yt-dlp.exe` con verificación SHA-256, actualización integrada desde la interfaz, recorte automático de **carátulas cuadradas 1:1** y limpieza de metadatos (`- Topic` y etiquetas de ruido).
- **Gestión avanzada de cola y flujo ágil**: Soporte para **arrastrar y soltar URLs**, progreso en tiempo real (incluyendo descargas recibidas de clientes remotos), cancelación de árboles de procesos, reintentos inteligentes (local vs. remoto) y detección de duplicados en tu biblioteca.
- **Actualizaciones**: Soporte para `tauri-plugin-updater` con firmas verificadas y fallback directo a los binarios de GitHub Releases.

---

## Requisitos en tiempo de ejecución

- **Linux**:
  - `ffmpeg` (necesario para convertir/fusionar audio MP3/M4A/FLAC/OPUS/WAV y video con carátulas e ID3).
  - `webkit2gtk-4.1` y `gtk3` (si instalas `.deb` o desde AUR).
  - Opcional: `libayatana-appindicator` para el icono en la bandeja del sistema.
- **Windows**:
  - `ffmpeg` disponible en el `PATH` del sistema (por ejemplo: `winget install Gyan.FFmpeg`).
  - WebView2 Runtime (el instalador NSIS/MSI descarga el bootstrapper automáticamente si falta).
- **`yt-dlp`**:
  - Se empaqueta como sidecar independiente en los releases oficiales y también puede actualizarse en caliente desde la app (`<app_data_dir>/bin/yt-dlp[.exe]`). Si existe en el `PATH` del sistema, actúa como respaldo.

---

## Modo Remoto (LAN / Tailscale)

1. Abre **SnapStream** en tu PC principal. El servidor HTTP local arranca automáticamente en `0.0.0.0:48792`.
2. Abre el modal **Servidor Remoto** en la barra lateral para ver tus direcciones IP detectadas (`LAN`, `Tailscale`, otras), configurar las **carpetas remotas separadas** (audio y video/imagen), mostrar el **código QR** o copiar el **enlace de emparejamiento `snapstream://pair`** (o el **Token Bearer** por separado).
   - El token se persiste en `<app_data_dir>/server_token` y puede regenerarse en cualquier momento.
3. En otro equipo o en el APK de Android, abre **Configurar Remoto** y pega el **enlace de emparejamiento** (o introduce manualmente la IP LAN/Tailscale y el **Token Bearer**), pulsa **Probar conexión** y guarda.
4. Todas las rutas `/api/*` (excepto `GET /api/ping`) requieren `Authorization: Bearer <token>`.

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

El workflow `.github/workflows/android.yml` compila el APK para `arm64-v8a`. Para releases firmados en tags `v*`, configura estos secretos en el repositorio:

- `ANDROID_KEYSTORE_BASE64`: Keystore JKS/PKCS12 codificado en Base64.
- `ANDROID_KEYSTORE_PASSWORD`: Contraseña del keystore.
- `ANDROID_KEY_ALIAS`: Alias de la clave de firma.
- `ANDROID_KEY_PASSWORD`: Contraseña de la clave.

---

## Licencia

Distribuido bajo la licencia [MIT](LICENSE).
