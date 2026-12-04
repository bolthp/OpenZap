#!/usr/bin/env bash
# Builds the AppImage: OpenZap with its own libmpv, so nothing has to be
# installed. Runs on Ubuntu 22.04 (CI: release.yml), so it starts on
# distributions with glibc 2.35 or newer.
#
#   scripts/build-appimage.sh deps PREFIX
#       Builds libmpv and what Ubuntu 22.04 has too old for it into PREFIX.
#       Library versions follow the Flatpak manifest (flatpak/*.yml); keep
#       them in step. Packages: see APT_PACKAGES below.
#   scripts/build-appimage.sh package PREFIX BINARY OUTPUT
#       Puts BINARY (target/release/openzap), libmpv and the libraries it
#       needs into an AppImage at OUTPUT.
#   scripts/build-appimage.sh packages | deps-key
#       The Ubuntu packages to install; a key for caching PREFIX (it changes
#       with anything that changes what `deps` builds).
#
# Graphics drivers, libGL/libEGL, X11 and the sound server stay the host's
# (linuxdeploy's exclude list). libva is bundled in a recent version, so it
# can load the host's VA-API drivers, old and new.
set -euo pipefail

# Build dependencies on Ubuntu 22.04 (apt-get install), for CI.
APT_PACKAGES="build-essential pkg-config nasm git curl ca-certificates file
python3-pip python3-venv autoconf automake libtool gettext autopoint
libffi-dev libexpat1-dev libxml2-dev
libfreetype-dev libfribidi-dev libharfbuzz-dev libfontconfig-dev libpng-dev zlib1g-dev
libgnutls28-dev
libx11-dev libx11-xcb-dev libxcb1-dev libxcb-dri3-dev libxext-dev libxrandr-dev libxinerama-dev
libxss-dev libxpresent-dev libxkbcommon-dev libxfixes-dev
libegl-dev libgl-dev libgbm-dev
libpulse-dev libasound2-dev libudev-dev"

# Tools to pack the AppImage, pinned (release tag and SHA-256).
LINUXDEPLOY_URL=https://github.com/linuxdeploy/linuxdeploy/releases/download/1-alpha-20251107-1/linuxdeploy-x86_64.AppImage
LINUXDEPLOY_SHA256=c20cd71e3a4e3b80c3483cef793cda3f4e990aca14014d23c544ca3ce1270b4d
APPIMAGE_PLUGIN_URL=https://github.com/linuxdeploy/linuxdeploy-plugin-appimage/releases/download/1-alpha-20250213-1/linuxdeploy-plugin-appimage-x86_64.AppImage
APPIMAGE_PLUGIN_SHA256=992d502a248e14ab185448ddf6f6e7d25558cb84d4623c354c3af350c25fccb3

# The bundled libva, for hosts with an older one. OpenZap loads the host's
# libva instead when it is at least as new (its drivers need it):
# BUNDLED_LIBVA in src/player/libva.rs must match (checked by `package`).
LIBVA_VERSION=2.22.0

# VA-API drivers are looked for where distributions put them.
VA_DRIVER_DIRS=/usr/lib/x86_64-linux-gnu/dri:/usr/lib64/dri:/usr/lib/dri

root=$(cd "$(dirname "$0")/.." && pwd)
jobs=$(nproc)

# git clone of a tag, checked against its commit.
fetch_git() { # URL TAG COMMIT DIR [--recursive]
    local url=$1 tag=$2 commit=$3 dir=$4
    rm -rf "$dir"
    git -c advice.detachedHead=false clone --quiet --depth 1 --branch "$tag" \
        ${5:+--recurse-submodules --shallow-submodules} "$url" "$dir"
    local got
    got=$(git -C "$dir" rev-parse HEAD)
    if [ "$got" != "$commit" ]; then
        echo "$url $tag is $got, expected $commit" >&2
        exit 1
    fi
}

fetch_file() { # URL SHA256 FILE
    curl -fsSL -o "$3" "$1"
    echo "$2  $3" | sha256sum -c --quiet -
}

meson_build() { # SRC [OPTIONS...]
    local src=$1
    shift
    meson setup "$src/build" "$src" --prefix="$prefix" --libdir=lib \
        --buildtype=release -Ddefault_library=shared "$@"
    ninja -C "$src/build" -j "$jobs"
    ninja -C "$src/build" install
}

deps() {
    prefix=$(mkdir -p "$1" && cd "$1" && pwd)
    local src="$prefix/src"
    mkdir -p "$src"
    # Ubuntu 22.04's meson is too old for mpv; jinja2 is for libplacebo.
    python3 -m venv "$prefix/venv"
    "$prefix/venv/bin/pip" install --quiet meson==1.9.1 ninja==1.13.0 jinja2==3.1.6
    export PATH="$prefix/venv/bin:$prefix/bin:$PATH"
    export PKG_CONFIG_PATH="$prefix/lib/pkgconfig:$prefix/share/pkgconfig"
    export LD_LIBRARY_PATH="$prefix/lib"

    # mpv needs newer versions than Ubuntu 22.04 has.
    fetch_git https://gitlab.freedesktop.org/wayland/wayland.git 1.24.0 \
        736d12ac67c20c60dc406dc49bb06be878501f86 "$src/wayland"
    meson_build "$src/wayland" -Ddocumentation=false -Dtests=false -Ddtd_validation=false

    fetch_git https://gitlab.freedesktop.org/wayland/wayland-protocols.git 1.45 \
        0091197f5c1b1f2c131f1410e99f9c95d50646be "$src/wayland-protocols"
    meson_build "$src/wayland-protocols" -Dtests=false

    fetch_git https://gitlab.freedesktop.org/mesa/drm.git libdrm-2.4.125 \
        76a1e97a9a7c29fa3035bb370d654791bdc23d90 "$src/libdrm"
    meson_build "$src/libdrm" -Dtests=false -Dman-pages=disabled -Dvalgrind=disabled \
        -Dcairo-tests=disabled

    fetch_git https://github.com/intel/libva.git "$LIBVA_VERSION" \
        217da1c28336d6a7e9c0c4cb8f1c303968a675f1 "$src/libva"
    meson_build "$src/libva" -Ddriverdir="$VA_DRIVER_DIRS" -Denable_docs=false \
        -Dwith_x11=yes -Dwith_wayland=yes -Dwith_glx=no

    # From here as in the Flatpak manifest.
    fetch_git https://github.com/libass/libass.git 0.17.5 \
        4a05d8127f525943ebf45fdc6497c9e665947f0d "$src/libass"
    (cd "$src/libass" && ./autogen.sh >/dev/null &&
        ./configure --prefix="$prefix" --disable-static --enable-asm \
            --enable-fontconfig >/dev/null &&
        make -j "$jobs" >/dev/null && make install >/dev/null)

    fetch_git https://github.com/zapping-vbi/zvbi.git v0.2.46 \
        34bb6f660c5c1bacd4a66cc7b22311e4ca3c1ab5 "$src/zvbi"
    (cd "$src/zvbi" && ./autogen.sh >/dev/null 2>&1 &&
        ./configure --prefix="$prefix" --disable-static --disable-examples \
            --disable-tests --without-doxygen --without-x >/dev/null &&
        make -j "$jobs" >/dev/null && make install >/dev/null)

    fetch_file https://ffmpeg.org/releases/ffmpeg-9.0.2.tar.xz \
        8c3850283eb25fa026482078a04051e0be17347b09ef81a0849bec15a96e002e "$src/ffmpeg.tar.xz"
    rm -rf "$src/ffmpeg" && mkdir "$src/ffmpeg"
    tar --no-same-owner -xJf "$src/ffmpeg.tar.xz" -C "$src/ffmpeg" --strip-components=1
    (cd "$src/ffmpeg" && ./configure --prefix="$prefix" --disable-debug --disable-doc \
        --disable-static --disable-programs --enable-shared --enable-gpl \
        --enable-version3 --enable-gnutls --enable-libass --enable-libfreetype \
        --enable-libzvbi --enable-libdrm --enable-vaapi >/dev/null &&
        make -j "$jobs" >/dev/null && make install >/dev/null)

    fetch_git https://code.videolan.org/videolan/libplacebo.git v7.387.0 \
        275f7dea27924cdd34ab2e6c20e448b6bc4fab65 "$src/libplacebo" --recursive
    meson_build "$src/libplacebo" -Dvulkan=disabled -Dopengl=enabled -Dshaderc=disabled \
        -Dglslang=disabled -Ddemos=false -Dtests=false

    fetch_git https://github.com/mpv-player/mpv.git v0.42.0 \
        b0841e8c4d156b8403dc1876c4cbd9011eb583f3 "$src/mpv"
    # PipeWire: Ubuntu 22.04's is too old; sound goes through PulseAudio,
    # which PipeWire systems offer as well.
    meson_build "$src/mpv" -Dlibmpv=true -Dcplayer=false -Dbuild-date=false \
        -Dlua=disabled -Djavascript=disabled -Dmanpage-build=disabled \
        -Dhtml-build=disabled -Dpdf-build=disabled -Dgl=enabled -Degl=enabled \
        -Degl-wayland=enabled -Degl-x11=enabled -Dvaapi=enabled -Dvaapi-x11=enabled \
        -Dvaapi-wayland=enabled -Dpulse=enabled -Dpipewire=disabled -Dalsa=enabled \
        -Dwayland=enabled -Dx11=enabled
    rm -rf "$src"
}

package() {
    prefix=$(cd "$1" && pwd)
    local binary=$2 output=$3
    local work
    work=$(mktemp -d)
    trap "rm -rf '$work'" EXIT
    fetch_file "$LINUXDEPLOY_URL" "$LINUXDEPLOY_SHA256" "$work/linuxdeploy"
    fetch_file "$APPIMAGE_PLUGIN_URL" "$APPIMAGE_PLUGIN_SHA256" \
        "$work/linuxdeploy-plugin-appimage"
    chmod +x "$work/linuxdeploy" "$work/linuxdeploy-plugin-appimage"

    local want have
    want=$(sed -n 's/.*BUNDLED_LIBVA: u32 = \([0-9]*\);/\1/p' "$root/src/player/libva.rs")
    have=$(echo "$LIBVA_VERSION" | awk -F. '{ print $2 * 100 + $3 }')
    if [ "$want" != "$have" ]; then
        echo "BUNDLED_LIBVA ($want) in src/player/libva.rs does not match libva $LIBVA_VERSION" >&2
        exit 1
    fi

    local id=io.github.bolthp.OpenZap appdir="$work/AppDir"
    mkdir -p "$appdir/usr/share/metainfo"
    cp "$root/flatpak/$id.metainfo.xml" "$appdir/usr/share/metainfo/$id.appdata.xml"
    cp "$root/assets/icon.png" "$work/$id.png"
    mkdir -p "$appdir/usr/share/doc/openzap"
    cp "$root/LICENSE" "$root/README.md" "$root"/assets/fonts/*-LICENSE.txt \
        "$appdir/usr/share/doc/openzap/"

    # libmpv is loaded at run time, so linuxdeploy is told about it; it
    # finds everything libmpv links to. The run-time search path
    # ($ORIGIN/../lib) lets OpenZap's dlopen find it. libwayland-client is
    # on linuxdeploy's exclude list, but libmpv needs a newer one (1.23) than
    # older hosts have. In a Wayland session winit opens it first, through
    # the same search path, so ours is used (it is backwards compatible);
    # under X11 the host's EGL may load the older one, which is fine there:
    # libmpv's Wayland code is not used and symbols are bound lazily.
    # libxkbcommon stays the host's: an older one cannot read the host's
    # keyboard (Compose) files ("unrecognized keysym" errors, dead keys).
    (cd "$work" &&
        APPIMAGE_EXTRACT_AND_RUN=1 LD_LIBRARY_PATH="$prefix/lib" \
            LDAI_OUTPUT="$output" LINUXDEPLOY_OUTPUT_VERSION="${VERSION:-dev}" \
            ./linuxdeploy --appdir "$appdir" --executable "$binary" \
            --library "$prefix/lib/libmpv.so.2" \
            --library "$prefix/lib/libwayland-client.so.0" \
            --exclude-library 'libxkbcommon.so*' \
            --desktop-file "$root/flatpak/$id.desktop" --icon-file "$work/$id.png" \
            --output appimage)
}

case "${1:-}" in
deps) deps "$2" ;;
package) package "$2" "$(readlink -f "$3")" "$(readlink -f "$(dirname "$4")")/$(basename "$4")" ;;
packages) echo $APT_PACKAGES ;;
deps-key)
    # From the package list to the end of deps(), without the tool pins.
    sed -n '/^APT_PACKAGES=/,/^package()/p' "$0" | grep -vE '^(LINUXDEPLOY|APPIMAGE_PLUGIN)_' |
        sha256sum | cut -c1-16
    ;;
*)
    echo "usage: $0 deps PREFIX | package PREFIX BINARY OUTPUT | packages | deps-key" >&2
    exit 2
    ;;
esac
