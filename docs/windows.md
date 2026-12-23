# Fase 5: Windows

Funciona en Windows 11 con una RTX 3060 Ti y FFmpeg 9.1. Falta probarlo en más equipos.

## Preparar el equipo
- Rust (rustup) con las herramientas de C++ de Visual Studio.
- FFmpeg en el PATH, con `ffprobe`. Mejor la versión 8 o posterior, por `gfxcapture`.
- WebView2, que Windows 11 ya trae.

`cargo test` y `cargo run --release -- doctor` son las primeras comprobaciones. Las que tocan el equipo:
```sh
cargo test -p fast-clip-platform --test recorder_live -- --ignored --test-threads=1   # graba la pantalla
cargo test -p fast-clip-platform --test windows_live -- --ignored   # papelera y arranque automático
```

## Instalador
```powershell
winget install JRSoftware.InnoSetup   # solo la primera vez
powershell -ExecutionPolicy Bypass -File scripts\build-installer.ps1
```
Deja en `dist` un instalador para el usuario actual, sin permisos de administrador. Incluye FFmpeg 9.0.2
«essentials» (GPL v3, con su licencia): fast-clip lo usa antes que el del PATH por estar en su carpeta.
Actualiza con el programa abierto. Al desinstalar se conservan los clips, la biblioteca y los ajustes.
No está firmado, así que SmartScreen puede avisar en otros equipos.

## Cómo graba
- FFmpeg captura con `gfxcapture`, que también escala en la GPU, y NVENC codifica sin pasar por la CPU.
  Si eso falla, copia los fotogramas a la RAM; si tampoco hay `gfxcapture`, usa `ddagrab`.
  `scale_d3d11` no sirve: falla con esta gráfica al crear la textura.
- `platform/src/audio.rs` recoge el sonido del sistema y el micrófono con WASAPI, rellena los silencios
  y lo envía a FFmpeg por su entrada. Vídeo y sonido se colocan sobre el mismo reloj (`Clock`).
- FFmpeg devuelve MPEG-TS por una tubería. `core/src/mpegts.rs` lo corta en los fotogramas clave y lo
  guarda en RAM. Al guardar un clip se une con `-c copy`, sin archivos temporales.
- FFmpeg está en un «job» de Windows: si fast-clip muere, se cierra con él.

`fast-clip-window.exe` no abre consola: es el programa que deben usar los accesos directos. Si no se está
grabando, lo arranca. Con `--background` solo graba, y así lo llama el inicio de sesión.

El icono de la bandeja (`platform/src/tray.rs`) es del proceso que graba: cerrar la ventana sigue liberando
su memoria. La ventana no tiene marco: los botones y el arrastre son de la interfaz (`#window`), igual que en
Linux. Windows pone la sombra, las esquinas y tres de los bordes (`nativeFrame`).

## Comprobado
- 1080p60 constante con NVENC y con el procesador; pantalla secundaria en vertical escalada a 720p.
- Sonido y vídeo con unos 6 ms de diferencia. Guardar tarda unos 0,3 s con NVENC.
- F8 y Mayús+F8 con Chrome delante, dos pantallas, papelera, arranque automático y ventana.
- Un juego real (Banana Shooter): atajo, nombre del juego, imagen y sonido correctos.
- Instalar, actualizar y desinstalar con el programa abierto, en modo silencioso.
- Bandeja (abrir y recuperar la ventana) y botones de la ventana sin marco, antes de juntarla con Linux.

## Sin probar
- Los enlaces públicos (subir clips a un espacio propio), que aquí solo se ha comprobado que compilan.
- Todo lo que cambió al juntarla con la versión de Linux, que aquí solo se ha comprobado que compila: los botones
  de la ventana, el menú de la bandeja traducido, el cambio de idioma y los mensajes de error en inglés.
- Más juegos, sobre todo a pantalla completa exclusiva y con cambios de resolución en plena partida.
- AMD (AMF), Intel (QuickSync), portátiles con dos gráficas y HDR.
- Cambiar de altavoces mientras graba, bloquear la sesión, suspender el equipo y sesiones de más de 26 h.
- El arranque tras un inicio de sesión real y el selector de carpeta de la ventana.
- El instalador en un Windows recién instalado, sin FFmpeg ni WebView2, y en Windows 10.

## Falta por hacer
- Volver a arrancar si el proceso que graba falla: en Linux lo hace systemd.
- En Linux, `recorder/ffmpeg.rs` pasa `-thread_queue_size` a las entradas, y FFmpeg 9.1 lo rechaza.

## Reglas del proyecto
- Lo primero es el rendimiento: captura y codificación en la GPU, búfer en RAM, unión sin recomprimir.
- Lo que depende del sistema va en `crates/platform`; lo común, en `crates/core`.
- 1080p60 H.264 a 15-20 Mbps por defecto, y que funcione en cualquier equipo.
- Interfaz en español e inglés (ver README). Decir siempre qué no se ha podido probar.
