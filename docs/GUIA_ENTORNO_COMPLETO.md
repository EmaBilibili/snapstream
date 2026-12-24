# Guía completa: Biblioteca musical privada (SnapStream + Navidrome + Symfonium)

Esta guía te lleva **paso a paso** para armar tu propio servidor de música privado y autohospedado para tu biblioteca personal, donde:

- Gestionás archivos de audio y colecciones desde tu **PC** o desde el **celular** (con *Compartir → SnapStream* para enlaces públicos compatibles).
- Tu PC organiza cada pista en tu carpeta local con **carátula cuadrada 1:1**, metadatos limpios y **letras sincronizadas (`.lrc`)** opcionales.
- **Navidrome** indexa automáticamente tu carpeta de música en segundos.
- **Symfonium** reproduce tu biblioteca en Android con caché offline, tanto en el Wi-Fi de tu casa como fuera de ella mediante **Tailscale**.

> [!NOTE]
> **Uso responsable:** esta guía está pensada para organizar tu propia biblioteca legal (CDs propios, compras digitales sin DRM en tiendas como Bandcamp/Qobuz/iTunes, grabaciones propias o material bajo licencia Creative Commons/dominio público). SnapStream no aloja contenido ni elude DRM; respetá siempre los derechos de autor y los términos de servicio de cada plataforma.

> [!TIP]
> No hace falta saber programar ni abrir puertos en tu router. Si seguís los pasos en orden, en unos **15 minutos** lo tenés todo andando.

---

## Cómo funciona todo junto

```mermaid
flowchart LR
    Phone["📱 Celular Android<br/>Enlaces públicos / SnapStream"] -->|"Compartir URL (LAN o Tailscale :48792)"| PC["💻 Tu PC con SnapStream<br/>Procesa OPUS/MP3 + Carátula + .lrc"]
    PC -->|"Guarda archivos + avisa escaneo"| Music["📁 Carpeta de música<br/>(navidrome/music)"]
    Music -->|"Indexa en segundos"| Navi["🎵 Navidrome<br/>Servidor de música (:4533)"]
    Navi -->|"Streaming + letras + caché offline"| Symf["🎧 Symfonium en Android<br/>Reproductor para tu biblioteca"]
```

1. **SnapStream (PC)** hace el trabajo pesado: baja la música, limpia los títulos, incrusta la carátula cuadrada, busca la letra sincronizada en LRCLIB y le avisa a Navidrome.
2. **Navidrome (PC)** convierte tu carpeta de música en un servidor propio de streaming (liviano y gratuito).
3. **SnapStream (Android)** te deja mandar canciones o álbumes a tu PC con un toque desde el menú **Compartir** y explorar **Descubrir / Radar**.
4. **Symfonium (Android)** se conecta a Navidrome y te da una experiencia de reproductor moderna, rápida y con descarga offline automática.
5. **Tailscale (PC + Android)** une tu celular y tu PC de forma privada cuando salís de casa, sin tocar configuraciones del router.

---

## Paso 1 — Instalar SnapStream en tu PC (Windows y Linux)

### En Windows

1. Entrá a la página oficial de descargas: [**GitHub Releases (última versión)**](https://github.com/EmaBilibili/snapstream/releases/latest).
2. Descargá el instalador **`SnapStream_0.6.2_x64-setup.exe`** (o el `.msi`) y ejecutalo.
   - Si aparece el aviso de *Windows SmartScreen* ("Windows protegió su PC"), hacé clic en **Más información → Ejecutar de todas formas**.
3. Abrí **SnapStream**. En la esquina inferior izquierda (bloque **Motor**):
   - `yt-dlp` ya viene incluido y listo.
   - Si ves `ffmpeg` en amarillo, tocá el botón **Instalar FFmpeg** y esperá unos segundos: SnapStream lo descarga y configura solo en 1 clic.
4. **Permitir el puerto `48792` en el Firewall de Windows** (para que el celular pueda hablar con tu PC):
   - Si Windows te muestra la ventana de alerta del Firewall al abrir SnapStream, marcá **Redes privadas** y tocá **Permitir acceso**.
   - Si no apareció (o querés asegurarte), abrí **PowerShell como Administrador** y ejecutá:
     ```powershell
     New-NetFirewallRule -DisplayName "SnapStream LAN" -Direction Inbound -Protocol TCP -LocalPort 48792 -Action Allow -Profile Private
     ```

### En Linux

1. Descargá el paquete que prefieras desde [**GitHub Releases**](https://github.com/EmaBilibili/snapstream/releases/latest):
   - **Universal (`.AppImage`)**:
     ```bash
     chmod +x SnapStream_0.6.2_amd64.AppImage
     ./SnapStream_0.6.2_amd64.AppImage
     ```
   - **Ubuntu / Debian (`.deb`)**:
     ```bash
     sudo apt install ./SnapStream_0.6.2_amd64.deb ffmpeg
     ```
   - **Fedora / openSUSE (`.rpm`)**:
     ```bash
     sudo dnf install ./SnapStream-0.6.2-1.x86_64.rpm ffmpeg
     ```
   - **Arch Linux / CachyOS (AUR)**:
     ```bash
     cd aur-package && makepkg -si
     ```
2. Asegurate de tener `ffmpeg` instalado (`ffmpeg -version`).
3. **Permitir el puerto `48792` en el firewall** (solo si usás firewall activo):
   - Con **UFW** (Ubuntu/Mint/Arch):
     ```bash
     sudo ufw allow 48792/tcp
     ```
   - Con **firewalld** (Fedora/RHEL):
     ```bash
     sudo firewall-cmd --add-port=48792/tcp --permanent
     sudo firewall-cmd --reload
     ```

### Dejar SnapStream listo al encender la PC

En la barra lateral izquierda de SnapStream, hacé clic en **Servidor LAN** (abajo, con el punto verde) y activá el interruptor **Inicio automático minimizado en bandeja**. Así tu PC queda lista para recibir canciones apenas prende.

---

## Paso 2 — Instalar Navidrome (tu servidor de música)

**Navidrome** lee tu carpeta de música y la sirve por el puerto `4533` usando el estándar **Subsonic API** (compatible con Symfonium y decenas de apps).

### Opción A — Windows

1. Descargá la última versión para Windows (`navidrome_*_windows_amd64.zip`) desde [navidrome.org/docs/installation/windows](https://www.navidrome.org/docs/installation/windows/).
2. Descomprimí el `.zip` en una carpeta fija, por ejemplo `C:\Navidrome`.
3. Creá tu carpeta de música, por ejemplo `C:\Musica`.
4. Dentro de `C:\Navidrome`, creá un archivo llamado `navidrome.toml` con este contenido:
   ```toml
   MusicFolder = "C:\\Musica"
   Port = 4533
   ```
5. Ejecutá `navidrome.exe` (podés crear un acceso directo en `shell:startup` para que arranque con Windows).
6. Abrí en tu navegador **`http://localhost:4533`** y creá tu usuario y contraseña de administrador.
7. Abrí el puerto `4533` en el Firewall de Windows (PowerShell como Administrador):
   ```powershell
   New-NetFirewallRule -DisplayName "Navidrome" -Direction Inbound -Protocol TCP -LocalPort 4533 -Action Allow -Profile Private
   ```

### Opción B — Linux con Docker (la más rápida y prolija)

1. Creá una carpeta para Navidrome y su biblioteca:
   ```bash
   mkdir -p ~/navidrome/data ~/navidrome/music
   cd ~/navidrome
   ```
2. Creá el archivo `docker-compose.yml`:
   ```yaml
   services:
     navidrome:
       image: deluan/navidrome:latest
       user: "1000:1000"
       ports:
         - "4533:4533"
       restart: unless-stopped
       environment:
         ND_SCANSCHEDULE: 1h
         ND_LOGLEVEL: info
       volumes:
         - "./data:/data"
         - "./music:/music:ro"
   ```
   > Si tu UID/GID no es `1000:1000`, podés verificarlo con `id -u` y `id -g`.
3. Levantá Navidrome:
   ```bash
   docker compose up -d
   ```
4. Abrí el puerto `4533` si usás firewall (`sudo ufw allow 4533/tcp`) y entrá a **`http://localhost:4533`** para crear tu usuario administrador.

> **¿Sin Docker en Linux?** Podés instalar Navidrome como paquete nativo (`.deb` oficial o `navidrome-bin` en AUR), configurar `MusicFolder` en `/etc/navidrome/navidrome.toml` apuntando a tu carpeta de música, y activarlo con `sudo systemctl enable --now navidrome`.

### Conectar Navidrome con SnapStream (Auto-Sync)

Ahora conectamos ambos para que cada canción que descargues aparezca sola en tu biblioteca:

1. En **SnapStream (PC)**, hacé clic en **Servidor LAN** (abajo a la izquierda).
2. Bajá hasta **Destino remoto y Navidrome (Auto-Sync)** y completá:
   - **Carpeta remota de audio / música**: elegí la carpeta que usa Navidrome (por ejemplo `C:\Musica` en Windows o `/home/tu-usuario/navidrome/music` en Linux).
   - **Carpeta remota de video/imagen** *(opcional)*: elegí otra carpeta (por ejemplo `Descargas` o `Videos`) para que los videos de TikTok/YouTube no se mezclen con tu música.
   - **URL de Navidrome**: `http://127.0.0.1:4533`
   - **Usuario admin** y **Contraseña**: los que creaste recién en Navidrome.
   - Dejá activado **Letras sincronizadas (.lrc vía LRCLIB)** para guardar automáticamente las letras junto a cada pista.
3. Hacé clic en **Guardar configuración** y probá el botón **Escanear ahora** para confirmar la conexión.
4. En la pantalla principal de **Descargar URL**, elegí también esa misma carpeta de música como carpeta local de destino y formato **OPUS** (o **MP3 320 kbps** si preferís).

---

## Paso 3 — Instalar SnapStream en Android y emparejar con QR

1. Desde tu celular, abrí [**GitHub Releases**](https://github.com/EmaBilibili/snapstream/releases/latest) y descargá **`SnapStream-v0.6.2-android-arm64.apk`**.
2. Tocalo para instalar. Si Android avisa por seguridad, habilitá **Instalar apps desconocidas** para tu navegador o gestor de archivos.
3. **Emparejá con tu PC en 10 segundos**:
   - En tu **PC**, abrí **Servidor LAN** y tocá **Mostrar QR**.
   - En tu **Android**, tocá el botón de **PC remota** arriba a la derecha → **Escanear QR**.
   - Apuntá la cámara al código QR de la pantalla. SnapStream carga automáticamente la IP de tu casa, tu IP de Tailscale (si ya está activo) y el token seguro.
   - Tocá **Guardar**. El indicador queda en verde.

   *(Si preferís no usar cámara, en la PC tocá **Copiar enlace de emparejamiento**, enviátelo y tocalo o pegalo en Android con **Pegar enlace de emparejamiento**.)*

### Enviar enlaces en 1 toque desde cualquier app

1. Abrí cualquier app con enlaces públicos compatibles (por ejemplo, contenido propio, podcasts o material con licencia libre).
2. Tocá **Compartir → SnapStream**.
3. Tocá **Enviar a PC** (o activá el envío automático dentro del modal para enviarlo directo).
4. Tu PC procesa el archivo en segundo plano, agrega carátula 1:1 y `.lrc` (si están disponibles), y le avisa a Navidrome.

---

## Paso 4 — Configurar Symfonium en Android

**Symfonium** es uno de los mejores reproductores de música para Android (interfaz moderna, Android Auto, Chromecast, letras sincronizadas y caché offline real).

1. Instalá **Symfonium** desde Google Play Store.
2. Al abrirla, elegí **Agregar proveedor de medios → Subsonic** (Navidrome usa el protocolo Subsonic).
3. Completá los datos de conexión:
   - **Host / URL**: `http://192.168.1.50:4533` *(reemplazá `192.168.1.50` por la IP LAN que te muestra SnapStream en **Servidor LAN**)*.
   - **Usuario y contraseña**: los de tu cuenta de Navidrome.
4. Tocá **Conectar** y esperá unos segundos mientras sincroniza tu biblioteca.

### Recomendado: activar caché offline inteligente

Para que tu música siga sonando en el subte, la ruta o con mala señal:

- En Symfonium entrá a **Ajustes → Reproducción → Caché** y activá la **caché automática de reproducción** (por ejemplo 4–8 GB). Todo lo que escuchás queda guardado en el celular automáticamente.
- También podés marcar tus playlists favoritas o álbumes con el botón **Disponible sin conexión** para bajarlos por Wi-Fi.
- Para datos móviles, en **Ajustes → Reproducción → Transcodificación** podés elegir **OPUS 128–160 kbps** (si bajaste en OPUS con SnapStream, ni siquiera hace falta transcodificar: ocupa poquísimos megas).

---

## Paso 5 — Escuchar y descargar fuera de casa (Tailscale gratis)

Cuando salís de tu Wi-Fi, la IP local (`192.168.1.50`) deja de verse. Con **Tailscale** creás una red privada cifrada entre tu PC y tu celular en 2 minutos, gratis para uso personal y sin tocar tu router.

1. Creá una cuenta gratuita en [tailscale.com](https://tailscale.com) (podés entrar con Google, GitHub o Microsoft).
2. **En tu PC**:
   - **Windows**: descargá e instalá Tailscale desde [tailscale.com/download/windows](https://tailscale.com/download/windows) e iniciá sesión.
   - **Linux**:
     ```bash
     curl -fsSL https://tailscale.com/install.sh | sh
     sudo tailscale up
     ```
3. **En tu Android**: instalá **Tailscale** desde Google Play, iniciá sesión con la **misma cuenta** y activá el interruptor de conexión.
4. **Obtené tu IP de Tailscale**:
   - Abrí **Servidor LAN** en SnapStream PC: verás una nueva dirección con etiqueta **`Tailscale`** con formato `100.x.x.x` (por ejemplo `100.64.0.10`).
5. **Actualizá SnapStream Android** *(modo Automático)*:
   - La forma más rápida: abrí **Mostrar QR** en la PC y volvé a escanearlo desde SnapStream Android. El QR ahora trae **ambas IPs** (LAN + Tailscale) y activa el perfil **Automático (LAN → HTTPS → Tailscale)**.
   - Si preferís a mano: en **Configurar PC remota**, dejá `192.168.1.50` en *IP de red local*, pegá `100.64.0.10` en *IP de Tailscale*, elegí **Automático** y tocá **Guardar**.
   - **Resultado**: en casa usa Wi-Fi directo a máxima velocidad; afuera cambia solo a Tailscale. Si no tenés señal, guarda la descarga en cola y la envía automáticamente cuando vuelve internet.
6. **Actualizá Symfonium** *(cambio automático casa / calle)*:
   - En Symfonium entrá a **Ajustes → Gestionar proveedores de medios → tu servidor Navidrome → Editar**.
   - Dejá como conexión principal `http://192.168.1.50:4533` (Wi-Fi de casa) y agregá como **Conexión secundaria / alternativa** `http://100.64.0.10:4533` (Tailscale).
   - Symfonium prueba primero la red local y, si estás afuera, usa Tailscale sin que tengas que cambiar nada.

---

## Opcional — Modo silencioso `--headless` en Linux (~38 MB RAM)

Si usás Linux (en tu PC principal, una mini PC o una Raspberry/servidor doméstico), podés correr el servidor de SnapStream **sin interfaz gráfica** en segundo plano usando alrededor de **38 MB de RAM**.

1. Copiá el binario (o tu `.AppImage` renombrado) a `~/.local/bin/snapstream` y dale permisos de ejecución:
   ```bash
   mkdir -p ~/.local/bin
   cp SnapStream_0.6.2_amd64.AppImage ~/.local/bin/snapstream
   chmod +x ~/.local/bin/snapstream
   ```
   *(Si instalaste desde `.deb`, `.rpm` o AUR, editá `ExecStart` en el archivo `.service` para apuntar a `/usr/bin/snapstream --headless`.)*

2. Instalá y activá la unidad de `systemd` incluida en [`packaging/systemd/snapstream-headless.service`](../packaging/systemd/snapstream-headless.service):
   ```bash
   mkdir -p ~/.config/systemd/user
   cp packaging/systemd/snapstream-headless.service ~/.config/systemd/user/
   systemctl --user daemon-reload
   systemctl --user enable --now snapstream-headless.service
   ```

3. Comprobá que esté activo:
   ```bash
   systemctl --user status snapstream-headless.service
   ```

4. *(Opcional, para servidores sin sesión gráfica iniciada)* Habilitá `linger` para que arranque al prender el equipo sin loguearte:
   ```bash
   sudo loginctl enable-linger "$USER"
   ```

> [!NOTE]
> **Convivencia perfecta con la app de escritorio (v0.6.1+):** aunque tengas `snapstream-headless.service` corriendo en segundo plano, podés abrir la app gráfica de SnapStream cuando quieras para buscar música, explorar **Descubrir** o ver el código QR. La app detecta automáticamente que el demonio ya está activo en `:48792`, muestra el servidor en verde y **no lo detiene** cuando cerrás la ventana.

---

## Preguntas frecuentes y solución rápida de problemas

### El celular dice que no puede conectar con la PC
- **Misma red**: asegurate de que el celular y la PC estén en el mismo Wi-Fi (y no en una red de "Invitados" que aísla dispositivos).
- **Firewall**: verificá que los puertos **`48792`** (SnapStream) y **`4533`** (Navidrome) estén permitidos en tu Firewall de Windows o en `ufw` / `firewalld` en Linux.
- **Fuera de casa**: confirmá que la app de **Tailscale** esté conectada (interruptor activado) tanto en el celular como en la PC.
- **Token desactualizado**: si regeneraste el token en la PC, simplemente volvé a escanear el QR desde Android.

### Un enlace público da error al procesarse
Algunas plataformas cambian detalles internos cada cierto tiempo.
- Hacé clic en **Actualizar yt-dlp** en la barra lateral izquierda de SnapStream (bloque **Motor**). SnapStream baja la última versión oficial verificada con SHA-256 sin que tengas que reinstalar nada.

### Android bloquea la instalación del APK
Como SnapStream es software libre y se distribuye desde GitHub Releases (fuera de Play Store), Android pide confirmación la primera vez:
- Tocá **Configuración → Permitir desde esta fuente** para tu navegador o gestor de archivos, y volvé a tocar el `.apk`.
- En futuras actualizaciones, solo descargás el nuevo `.apk` y lo instalás encima sin perder tu configuración.

### Las canciones nuevas no aparecen todavía en Navidrome o Symfonium
1. En SnapStream PC abrí **Servidor LAN** y revisá que la **Carpeta remota de audio / música** coincida exactamente con la carpeta que escanea Navidrome.
2. Confirmá que **URL de Navidrome** (`http://127.0.0.1:4533`), **Usuario admin** y **Contraseña** estén guardados (debería verse la etiqueta verde **Activo**).
3. Tocá **Escanear ahora** en SnapStream y luego deslizá hacia abajo en Symfonium para refrescar.

### ¿Qué formato de audio conviene elegir?
- **OPUS (Recomendado)**: baja rapidísimo, pesa aproximadamente la mitad que MP3 320 kbps con excelente calidad, y funciona de maravilla con Navidrome y Symfonium.
- **M4A (AAC)**: muy liviano y compatible con casi cualquier reproductor o dispositivo Apple.
- **MP3 320 kbps**: compatibilidad universal (estéreos de auto viejos, pendrives).
- **FLAC**: sin pérdida de calidad (archivos más grandes, ideal si tenés espacio de sobra).

---

[← Volver a la página principal de SnapStream](../README.md)
