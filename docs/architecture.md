# Arquitectura de SnapStream

SnapStream es una aplicación multiplataforma (Linux, Windows y Android) construida con **Tauri v2 (Rust + Tokio + Hyper 1.x)** y **SvelteKit (Svelte 5 runes + TypeScript + Tailwind CSS v4)**.

---

## 1. Vista General del Sistema

```mermaid
flowchart LR
    subgraph UI["Frontend (Svelte 5 / TypeScript)"]
        Views["Componentes UI\n(Obsidian Studio)"]
        State["Estado reactivo\n(.svelte.ts runes)"]
        IPC["Cliente IPC tipado\n(src/lib/ipc/client.ts)"]
        Views --> State --> IPC
    end

    subgraph Backend["Backend (Rust / Tauri v2)"]
        Cmds["commands/*\n(19 comandos Tauri)"]
        Services["services/*\n(ytdlp, downloader, library,\nbinaries, security, updater,\nmetadata, remote_client)"]
        Platform["platform/*\n(process, shell, tray)"]
        Http["server/*\n(Hyper 1.x async :48792)"]
        AppState["AppState\n(Semaphore, CancellationToken,\nBearer token, reqwest::Client)"]

        Cmds --> Services
        Http --> Services
        Services --> Platform
        Services --> AppState
    end

    subgraph External["Binarios & Red"]
        YtDlp["yt-dlp sidecar / app-data"]
        FFmpeg["ffmpeg (PATH del sistema)"]
        Remote["Cliente remoto / Android APK\n(LAN / Tailscale)"]
    end

    IPC <-->|invoke / download-progress| Cmds
    Platform --> YtDlp
    YtDlp --> FFmpeg
    Remote <-->|HTTP + Bearer Token| Http
```

---

## 2. Estructura de Módulos

### Backend (`src-tauri/src/`)

- `error.rs` — Error estructurado `AppError` (via `thiserror`) serializado como `{ code, message }`.
- `config.rs` — Constantes de configuración (puerto del servidor, límites de concurrencia, tamaños máximos).
- `state.rs` — `AppState` gestionado por Tauri: `reqwest::Client` compartido, `Semaphore` global (máx. 3 descargas concurrentes para todos los modos), mapa de descargas activas con `CancellationToken`, token Bearer persistido en `<app_data_dir>/server_token`, estado del servidor y señal de apagado elegante.
- `models/` — Tipos de dominio serializables (`media.rs`, `download.rs`, `server.rs`).
- `platform/`
  - `process.rs` — Spawning multiplataforma: `CREATE_NO_WINDOW` en Windows, `PYTHONUTF8=1` / `PYTHONIOENCODING=utf-8` global, matado de árboles de procesos (Job Object en Windows, `setpgid` + `killpg` en Unix).
  - `shell.rs` — Apertura segura en el gestor de archivos del sistema (`explorer.exe /select,` en Windows, `dbus-send` / `xdg-open` en Linux, `open -R` en macOS) con expansión de `~`, validación de existencia y canonicalización.
  - `tray.rs` — Bandeja del sistema con carga dinámica segura de `libayatana-appindicator` en Linux y apagado ordenado al salir.
- `services/`
  - `binaries.rs` — Resolución de `yt-dlp` (`<app_data_dir>/bin`, junto al ejecutable con/sin target triple, `resource_dir`, `PATH`, `~/.local/bin`), detección de `ffmpeg`, y `update_ytdlp` (descarga HTTPS atómica).
  - `security.rs` — Validación de URLs con `url::Url`, protección SSRF (`validate_public_http_url` bloquea loopback/RFC1918/link-local), sanitización de nombres de archivo, allowlist de formatos de audio.
  - `ytdlp.rs` — Ejecución asíncrona con separador `--` antes de URLs, lectura segura de bytes (`from_utf8_lossy`, compatible con CP1252), parseo de progreso con throttling (~120 ms), timeouts y cancelación.
  - `downloader.rs` — Orquestación de descargas (audio/video/imagen) bajo semáforo compartido, validación MIME/tamaño para imágenes y emisión garantizada de evento terminal.
  - `library.rs` — Detección recursiva de duplicados con `walkdir` (`spawn_blocking`) y normalización Unicode.
  - `metadata.rs` — Scraper OpenGraph protegido contra SSRF (timeout 10 s, límite 2 MB).
  - `updater.rs` — Consulta a GitHub Releases para todos los formatos (`.AppImage`, `.deb`, `.rpm`, `.exe`, `.msi`, `.apk`).
  - `remote_client.rs` — Cliente HTTP hacia otra instancia de SnapStream con `Authorization: Bearer`.
- `server/` — Servidor HTTP asíncrono `hyper 1.x` en `0.0.0.0:48792` con límite de cuerpo (1 MB), timeouts, CORS estricto y apagado elegante.
- `commands/` — Capa delgada de 19 comandos Tauri agrupados por dominio (`media`, `download`, `library`, `remote`, `system`).

### Frontend (`src/`)

- `src/lib/types/` — Interfaces TypeScript estrictas (`media`, `download`, `remote`, `release`, `environment`).
- `src/lib/ipc/client.ts` — Wrappers tipados para los 19 comandos IPC, el evento `download-progress` y los plugins de actualización (`plugin-updater` / `plugin-process`).
- `src/lib/utils/` — Utilidades (`semver`, `clipboard`, `storage`, `format`).
- `src/lib/state/` — Módulos de estado reactivo con Svelte 5 runes (`toast`, `settings`, `downloads`, `media`, `updater`).
- `src/lib/components/` — UI modular **Obsidian Studio** (`Sidebar`, `UrlInspector`, `MediaPreviewCard`, `PlaylistDrawer`, `SearchPanel`, `SearchResultCard`, `DownloadQueue`, `DownloadItemCard`, `ActiveStrip`, `Toast`, `ui/Modal`, `ui/Select`, y modales en `modals/`).
- `src/routes/+page.svelte` — Contenedor delgado que coordina vistas, atajos (`Ctrl/Cmd+1/2/3`) y ciclo de vida de listeners.

---

## 3. Contrato IPC (Tauri Commands)

Todos los errores se devuelven estructurados como `{ code: string, message: string }`.

| Comando | Descripción |
| :--- | :--- |
| `get_default_download_dir()` | Ruta real de descargas del SO (`dirs::download_dir` / Tauri path API). |
| `check_environment()` | Detecta SO, `yt-dlp`, `ffmpeg` y estado/puerto del servidor HTTP. |
| `update_ytdlp()` | Descarga y reemplaza atómicamente `yt-dlp` en `<app_data_dir>/bin/`. |
| `get_media_info(url)` | Inspecciona video/audio/playlist individual o lista. |
| `search_music(query)` | Búsqueda de música con límite acotado de resultados. |
| `start_download(...)` | Inicia descarga local (`audio`, `video` o `image`). |
| `cancel_download(id)` | Cancela una descarga y termina su árbol de procesos. |
| `open_path_in_file_manager(path)` | Muestra archivo/carpeta en el explorador nativo. |
| `check_tracks_exist(target_dir, tracks)` | Comprueba duplicados locales en disco. |
| `get_server_info()` | Lista IPs detectadas (`lan`, `tailscale`, `other`), puerto, token y versión. |
| `regenerate_server_token()` | Genera y persiste un nuevo token Bearer aleatorio. |
| `ping_remote_server(pc_ip, token?)` | Comprueba conectividad y estado de autenticación del servidor remoto. |
| `send_remote_download(pc_ip, token?, item)` | Envía un trabajo de descarga al servidor remoto. |
| `get_remote_downloads(pc_ip, token?)` | Consulta el progreso real de las descargas remotas. |
| `cancel_remote_download(pc_ip, token?, id)` | Cancela una descarga remota. |
| `get_remote_media_info(pc_ip, token?, url)` | Inspecciona un enlace en el servidor remoto. |
| `search_remote_music(pc_ip, token?, query)` | Busca música en el servidor remoto. |
| `check_remote_tracks_exist(pc_ip, token?, tracks)` | Comprueba duplicados en el servidor remoto (sin exponer rutas locales). |
| `check_latest_release()` | Obtiene los assets disponibles del último release en GitHub. |

### Evento `download-progress`

Emitido hacia el frontend con throttling:

```json
{
  "id": "uuid-o-id",
  "percent": 42.5,
  "speed": "3.2MiB/s",
  "eta": "00:12",
  "status": "queued | downloading | processing | finished | skipped | cancelled | error",
  "output_path": null,
  "filename": null,
  "error_message": null,
  "skipped_reason": null
}
```

---

## 4. API HTTP LAN / Tailscale (`:48792`)

- **Autenticación**: Todas las rutas `/api/*`, salvo `GET /api/ping`, requieren el encabezado `Authorization: Bearer <token>`.
- **CORS**: Sin comodín `*`. Solo se refleja `Access-Control-Allow-Origin` para orígenes confiables de Tauri (`tauri://localhost`, `http://tauri.localhost`, `https://tauri.localhost`, `http://localhost:1420`).
- **Límites**: Tamaño máximo de cuerpo de 1 MB y timeouts por petición.

| Método | Ruta | Auth | Descripción |
| :--- | :--- | :---: | :--- |
| `GET` | `/api/ping` | Opcional | Estado del servicio, versión y `authenticated`. |
| `POST` | `/api/download` | Requerida | Encola una descarga en el equipo servidor. |
| `GET` | `/api/downloads` | Requerida | Lista el estado de la cola del servidor. |
| `POST` | `/api/downloads/{id}/cancel` | Requerida | Cancela una descarga en curso. |
| `GET`/`POST` | `/api/info` | Requerida | Inspecciona metadatos de una URL. |
| `GET`/`POST` | `/api/search` | Requerida | Busca pistas musicales. |
| `POST` | `/api/check_tracks` | Requerida | Devuelve `{ id, exists }` (no filtra rutas del disco). |

---

## 5. Empaquetado Multiplataforma y CI/CD

- **Sidecars (`bundle.externalBin`)**:
  - Linux: `src-tauri/binaries/yt-dlp-x86_64-unknown-linux-gnu` (binario standalone `yt-dlp_linux`).
  - Windows: `src-tauri/binaries/yt-dlp-x86_64-pc-windows-msvc.exe`.
  - Descarga y verificación SHA-256 automatizada con `scripts/fetch-sidecars.mjs`.
- **Targets de escritorio (`src-tauri/tauri.conf.json`)**:
  - Linux: `.AppImage`, `.deb` (dependencia `ffmpeg`), `.rpm`, más paquete AUR en `aur-package/`.
  - Windows: `.exe` (NSIS, `currentUser`, idiomas ES/EN) y `.msi` con WebView2 `downloadBootstrapper`.
- **Seguridad (CSP)**: Política estricta definida en `src-tauri/tauri.conf.json` restringiendo scripts, frames y orígenes de conexión.
- **Workflows (`.github/workflows/`)**:
  - `ci.yml`: Validación en PR y `main` (`npm run check`, `npm run build`, `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test` en Linux y Windows).
  - `release.yml`: Compilación en tags `v*` (y `workflow_dispatch` como borrador), firma del updater (`latest.json`), publicación de `SHA256SUMS`.
  - `android.yml`: Compilación APK `arm64-v8a` con firma persistente desde GitHub Secrets; solo adjunta al release en tags `v*`.
