<div align="center">

# SnapStream

**Organizá y descargá contenido multimedia para tu biblioteca personal — desde tu PC o celular.**

[![Versión](https://img.shields.io/badge/versión-v0.6.2-6366f1?style=for-the-badge)](https://github.com/EmaBilibili/snapstream/releases/latest)
[![Plataformas](https://img.shields.io/badge/Windows_%7C_Linux_%7C_Android-1e293b?style=for-the-badge)](https://github.com/EmaBilibili/snapstream/releases/latest)
[![Licencia MIT](https://img.shields.io/badge/licencia-MIT-10b981?style=for-the-badge)](LICENSE)

<br />

<a href="https://github.com/EmaBilibili/snapstream/releases/latest">
  <img src="https://img.shields.io/badge/⬇_DESCARGAR_SNAPSTREAM_v0.6.2-Windows_·_Linux_·_Android-7c3aed?style=for-the-badge" alt="Descargar SnapStream v0.6.2" height="44" />
</a>

<br /><br />

<img src="docs/screenshots/desktop-url.png" alt="SnapStream en escritorio — Descargar música en OPUS con carátula 1:1 y editor de metadatos" width="900" />

</div>

---

## ¿Qué podés hacer con SnapStream?

- **Audio listo para tu biblioteca**: guardá pistas en **OPUS**, **MP3 320 kbps**, **M4A** o **FLAC** con **carátula cuadrada 1:1**, metadatos editables y **letras sincronizadas (`.lrc`)** opcionales para Navidrome y Symfonium.
- **Enviá enlaces desde el celular en 1 toque**: desde cualquier app compatible en Android, tocá **Compartir → SnapStream** y tu PC procesa la tarea al instante (en tu Wi-Fi o de forma privada con Tailscale).
- **Descubrí lanzamientos sin salir de la app**: explorá **tendencias por país** (Argentina por defecto), **Éxitos Globales**, **playlists por categoría** (con rotación) y un **Radar automático** de novedades de los artistas en tu biblioteca.
- **Gestión de colecciones y Watchlist**: organizá playlists públicas y álbumes, elegí qué elementos incluir (detecta los que ya tenés en tu PC) o seguí colecciones actualizadas con **Watchlist**.
- **Videos e imágenes sin vueltas**: descargá videos hasta en **4K** o pegá **varios enlaces juntos** en un solo lote — también podés arrastrar links directo a la ventana.
- **Mantenimiento en 1 clic**: actualizá `yt-dlp` desde la barra lateral, instalá **FFmpeg** automáticamente en Windows y mantené tu biblioteca limpia sin tocar archivos importantes (`.m3u8` protegidos).

---

## Instalación rápida (sin complicaciones)

Entrá a [**GitHub Releases (última versión)**](https://github.com/EmaBilibili/snapstream/releases/latest) y elegí tu dispositivo:

### Windows
1. Descargá **`SnapStream_0.6.2_x64-setup.exe`** (o el `.msi`) e instalalo como cualquier programa.
2. Abrí SnapStream. Si en el bloque **Motor** (abajo a la izquierda) falta FFmpeg, tocá el botón **Instalar FFmpeg**: la app lo descarga y configura sola en 1 clic.
3. Si Windows pregunta por el Firewall, elegí **Redes privadas → Permitir acceso** para conectar tu celular.

### Linux
1. Descargá **`SnapStream_0.6.2_amd64.AppImage`** (universal), **`.deb`** (Ubuntu/Debian) o **`.rpm`** (Fedora).
2. Si usás el `.AppImage`, dale permiso de ejecución (clic derecho → *Propiedades → Permitir ejecutar*, o `chmod +x SnapStream_0.6.2_amd64.AppImage`) y abrilo.
3. Asegurate de tener `ffmpeg` instalado (en Arch Linux / CachyOS también tenés el paquete listo en [`aur-package/`](aur-package/)).

### Android
1. Desde tu celular, descargá **`SnapStream-v0.6.2-android-arm64.apk`**.
2. Tocá el archivo para instalarlo y activá **Instalar apps desconocidas** cuando Android te lo pida.
3. Emparejalo con tu PC escaneando el QR (toma 30 segundos).

---

## Conectá tu celular con tu PC en 30 segundos

1. En tu PC, hacé clic en **Servidor LAN** (abajo a la izquierda) y tocá **Mostrar QR**.
2. En tu celular, abrí **SnapStream**, tocá el botón de **PC** arriba a la derecha → **Escanear QR** y tocá **Guardar**.
3. **¡Listo!** Ya podés enviar enlaces públicos compatibles directo a tu PC desde Android, ver el progreso en vivo y consultar tu Radar desde el celular.

<table>
  <tr>
    <td width="68%" align="center" valign="top">
      <img src="docs/screenshots/desktop-server-qr.png" alt="Modal de Servidor LAN y Tailscale con código QR de emparejamiento" />
      <br />
      <sub><strong>1. En tu PC:</strong> abrí <em>Servidor LAN</em> y tocá <em>Mostrar QR</em>.</sub>
    </td>
    <td width="32%" align="center" valign="top">
      <img src="docs/screenshots/mobile-android.png" alt="SnapStream en Android conectado a la PC por red local" />
      <br />
      <sub><strong>2. En tu Android:</strong> escaneá el QR y mandá canciones a tu PC en 1 toque.</sub>
    </td>
  </tr>
</table>

---

## Galería visual

### Descubrir: Tendencias de tu país, Éxitos Globales y Radar
Mirá qué está sonando en Argentina (o el país que elijas) junto a los éxitos globales, con indicador **En PC** para saber al instante qué canciones ya tenés descargadas.

<div align="center">
  <img src="docs/screenshots/desktop-discover.png" alt="Pestaña Descubrir mostrando Top Argentina y Éxitos Globales" width="880" />
</div>

### Cola de descargas en tiempo real (locales y desde el celular)
Seguí varias descargas simultáneas, letras `.lrc` y pedidos que llegan desde tu celular identificados con la etiqueta **Remota**.

<div align="center">
  <img src="docs/screenshots/desktop-queue.png" alt="Cola de descargas con tareas activas, completadas y etiqueta Remota" width="880" />
</div>

---

> [!TIP]
> ### ¿Querés conectar tu biblioteca personal con Navidrome y Symfonium?
> Seguí nuestra [**Guía paso a paso: Biblioteca musical autohospedada (SnapStream + Navidrome + Symfonium)**](docs/GUIA_ENTORNO_COMPLETO.md) para organizar tu música local (CDs ripeados, compras sin DRM o contenido con licencia libre) en **Navidrome**, reproducirla en **Symfonium** con caché offline y acceder desde fuera de casa con **Tailscale**.

---

## Aviso legal (uso responsable)

SnapStream es una interfaz gráfica de código abierto para gestionar y descargar contenido multimedia local o en línea mediante [`yt-dlp`](https://github.com/yt-dlp/yt-dlp).

- **No aloja ni distribuye** contenido protegido por derechos de autor.
- **No elude ni desencripta DRM** de servicios de streaming.
- Está pensado para **contenido propio, dominio público, licencias Creative Commons, podcasts abiertos** o material para el cual cuentes con **autorización expresa del titular**.
- Cada usuario es responsable de cumplir las leyes de propiedad intelectual vigentes en su país y los términos de servicio de las plataformas que utilice.

---

<details>
<summary><strong>⚙️ Usuarios avanzados y desarrolladores (modo <code>--headless</code>, AUR, compilar desde código y arquitectura)</strong></summary>

<br />

### Modo servidor silencioso `--headless` en Linux (~38 MB RAM)

Podés correr únicamente el servidor HTTP remoto (`:48792`) y el monitor de Watchlist sin abrir ventana gráfica:

```bash
snapstream --headless
```

Unidad `systemd --user` incluida en [`packaging/systemd/snapstream-headless.service`](packaging/systemd/snapstream-headless.service):

```bash
mkdir -p ~/.config/systemd/user
cp packaging/systemd/snapstream-headless.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now snapstream-headless.service
```

> Desde **v0.6.1**, podés abrir la app gráfica de escritorio mientras `snapstream --headless` corre en segundo plano: detecta automáticamente el demonio activo en `127.0.0.1:48792`, muestra el estado en verde + QR y no detiene el servicio al cerrar la ventana.

### Instalación en Arch Linux (AUR)

```bash
cd aur-package
makepkg -si
```

### Compilar desde código fuente

**Requisitos:** Rust (stable), Node.js 20+, `ffmpeg` en el `PATH` y dependencias de Tauri v2 en Linux (`webkit2gtk-4.1`, `gtk3`, `libayatana-appindicator`).

```bash
git clone https://github.com/EmaBilibili/snapstream.git
cd snapstream

npm install
npm run sidecars      # Descarga y verifica yt-dlp standalone (SHA-256)
npm run tauri dev     # Modo desarrollo
npm run tauri build   # Compilación de producción (src-tauri/target/release/bundle/)
```

**Verificación y tests:**

```bash
npm run check
node scripts/patch-android-share.test.mjs
npm run build
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
```

### Documentación técnica

- Arquitectura, contratos IPC y API HTTP autenticada: [`docs/architecture.md`](docs/architecture.md)
- Guía del ecosistema completo (SnapStream + Navidrome + Symfonium + Tailscale): [`docs/GUIA_ENTORNO_COMPLETO.md`](docs/GUIA_ENTORNO_COMPLETO.md)

</details>

---

<div align="center">
  Distribuido bajo licencia <a href="LICENSE">MIT</a> · Hecho con Tauri v2, Svelte 5 y Rust.
</div>
