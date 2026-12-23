# fastclips

El programa se llama fastclips; el comando y sus carpetas, `fast-clip`.

Clips de videojuegos con los últimos segundos de partida. Para Linux y Windows (ver `docs/windows.md`).

En Debian y derivados, como paquete (aparece en el menú de aplicaciones y se quita con `sudo apt remove fastclips`):

```sh
./scripts/build-deb.sh                          # crea target/fastclips_0.1.0_amd64.deb
sudo apt install ./target/fastclips_0.1.0_amd64.deb
```

Sirve en la versión de Debian donde se crea o en una posterior. El instalador de Windows está en `docs/windows.md`.

Sin instalarlo:

```sh
cargo build --release
./target/release/fast-clip                 # abre la ventana y empieza a grabar
./target/release/fast-clip quit            # deja de grabar y cierra el proceso
./target/release/fast-clip background on   # graba también al iniciar sesión (off para quitarlo)
./target/release/fast-clip doctor          # comprueba FFmpeg, codificadores, pantallas y atajo
```

F8 guarda los últimos 30 s en Vídeos/fast-clip. Dos notas ascendentes: clip guardado; descendentes: algo ha fallado.
Cerrar la ventana libera su memoria, pero la grabación sigue. Queda un icono en la bandeja para volver a abrirla, pausar o salir.
GNOME solo enseña ese icono con la extensión AppIndicator; sin ella todo lo demás funciona igual.
En español o inglés (Ajustes > Idioma); al principio usa el idioma del sistema. La terminal, solo en español.

Necesita FFmpeg. En Linux, para grabar solo con la GPU, también gpu-screen-recorder:
`flatpak install flathub com.dec05eba.gpu_screen_recorder`. Sin él usa FFmpeg, que consume más CPU.
En Windows, el instalador ya incluye FFmpeg (ver `docs/windows.md`). Para compilarlo a mano, mejor la versión 8 o posterior.

## Enlaces públicos
«Copiar enlace» da una dirección que solo funciona en este equipo (o en la red de casa, si se activa). Para compartir
con cualquiera, aun con el equipo apagado, se puede conectar un espacio propio compatible con S3 en Ajustes > Enlaces públicos.
Solo se sube el clip en el que se pulse el botón de la nube, sin recomprimir y con un nombre imposible de adivinar.

Con Cloudflare R2:
1. Crear un espacio (*bucket*), por ejemplo `clips`.
2. En sus ajustes, activar la dirección pública de desarrollo (`https://pub-….r2.dev`) o conectar un dominio propio. Cloudflare limita la velocidad de la primera.
3. Crear una clave de API con permiso de lectura y escritura de objetos, solo para ese espacio.
4. En fastclips: dirección S3 `https://CUENTA.r2.cloudflarestorage.com/clips`, la dirección pública y las dos claves.

Al guardar se comprueba subiendo, abriendo y borrando un archivo diminuto. Las claves quedan en `cloud.toml`, junto a
`config.toml`, sin cifrar pero legible solo por el usuario. Al borrar un clip se quita también de internet; si no hay
conexión, se reintenta al abrir fastclips o al borrar otro.

## Quién codifica
Se prueba en este orden y se usa lo primero que funciona:
1. gpu-screen-recorder con la GPU.
2. FFmpeg con la GPU: NVENC, VAAPI o QuickSync, probados en cada tarjeta del equipo.
3. gpu-screen-recorder con el procesador.
4. FFmpeg con el procesador.

En Windows solo existen el 2 (NVENC, AMF o QuickSync) y el 4.

Con el procesador, si no llega al doble del tiempo real, baja a 720p60, 720p30 o 480p30.
Si un grabador se cae tres veces nada más empezar, se pasa al siguiente. Pausar y reanudar vuelve a empezar por el primero.
Ajustes muestra cuál está en uso; `encoder = "cpu"` obliga a usar el procesador.

## Estructura
- `crates/core`: lógica común (configuración, biblioteca SQLite, codificadores, miniaturas).
- `crates/platform`: lo que depende del sistema (atajo, pantallas, tarjetas gráficas, juego activo, sonido, grabación, papelera, arranque, bandeja).
- `crates/server`: interfaz (`ui/`), API local con clave y servidor de enlaces, separados.
- `crates/window`: ventana, en su propio proceso. No lleva marco del sistema: la interfaz dibuja los botones y los bordes, y le pide moverse con mensajes JSON (`Request`).

Textos: los de la interfaz se escriben en español en `app.js` y su traducción va en `ENGLISH`; los de Rust, con `t!("español", "inglés")`.
- `crates/app`: el programa `fast-clip` y el proceso que graba.

## Pruebas
```sh
cargo test
./scripts/test-hotkey.sh   # F8 y juego activo en un servidor X aislado (necesita Xephyr)
cargo test -p fast-clip-platform --test recorder_live -- --ignored --test-threads=1   # graba tu pantalla unos segundos; cierra antes fast-clip
```

## Sin probar
En Windows, juegos a pantalla completa exclusiva; GPU AMD e Intel (en Linux, la elección se prueba con equipos simulados), y Wayland (el atajo no es fiable allí).
El detalle de Windows está en `docs/windows.md`.
