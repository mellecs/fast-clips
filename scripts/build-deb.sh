#!/bin/sh
# Crea target/fastclips_VERSIÓN_ARQUITECTURA.deb para Debian y derivados.
# Sirve en la misma versión de Debian donde se crea, o en una posterior.
set -eu
cd "$(dirname "$0")/.."

# Sin esto, los programas llevarían dentro la ruta de la carpeta personal de quien compila.
# Va en su propia carpeta para no obligar a recompilar todo al volver a "cargo build".
cargo_home=${CARGO_HOME:-$HOME/.cargo}
export RUSTFLAGS="--remap-path-prefix=$HOME=/home --remap-path-prefix=$cargo_home=/cargo --remap-path-prefix=$PWD=/fastclips"
export CFLAGS="-ffile-prefix-map=$HOME=/home -ffile-prefix-map=$cargo_home=/cargo -ffile-prefix-map=$PWD=/fastclips"
export CARGO_TARGET_DIR="$PWD/target/deb"
cargo build --release --locked

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
arch=$(dpkg --print-architecture)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
root=$work/root

# Los dos programas van juntos: uno busca al otro en su misma carpeta.
install -Dm755 -s -t "$root/usr/bin" target/deb/release/fast-clip target/deb/release/fast-clip-window
install -Dm644 -t "$root/usr/share/applications" installer/fastclips.desktop
install -Dm644 assets/icon.png "$root/usr/share/icons/hicolor/256x256/apps/fastclips.png"
install -Dm644 -t "$root/usr/share/doc/fastclips" README.md

# Qué paquetes traen las bibliotecas que usan. La herramienta exige un debian/control.
mkdir "$work/debian"
printf 'Source: fastclips\n\nPackage: fastclips\nArchitecture: any\n' > "$work/debian/control"
libraries=$(cd "$work" && dpkg-shlibdeps -O root/usr/bin/fast-clip root/usr/bin/fast-clip-window |
    sed -n 's/^shlibs:Depends=//p')

mkdir "$root/DEBIAN"
cat > "$root/DEBIAN/control" <<END
Package: fastclips
Version: $version
Architecture: $arch
Maintainer: fastclips <fastclips@localhost>
Installed-Size: $(du -sk "$root/usr" | cut -f1)
Section: video
Priority: optional
Depends: $libraries, ffmpeg
Recommends: gstreamer1.0-libav, gstreamer1.0-plugins-good
Suggests: flatpak
Description: Clips de los últimos segundos de tus partidas
 Graba en segundo plano y guarda los últimos segundos al pulsar una tecla,
 con biblioteca, reproductor y enlaces para compartir.
 .
 Para grabar solo con la GPU conviene instalar además gpu-screen-recorder:
 flatpak install flathub com.dec05eba.gpu_screen_recorder
END

package=target/fastclips_${version}_$arch.deb
dpkg-deb --root-owner-group --build "$root" "$package" > /dev/null
echo "$package"
