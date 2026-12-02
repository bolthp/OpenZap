#!/usr/bin/env bash
# Builds the Flatpak and a single-file bundle:
#   scripts/flatpak-build.sh [openzap.flatpak]
# Needs flatpak and Flathub's org.flatpak.Builder (its Flatpak understands
# the manifest's conditional permissions; distribution flatpak-builders may
# not): flatpak install --user flathub org.flatpak.Builder
# Build files go to ~/.cache/openzap-flatpak (OPENZAP_FLATPAK_WORK).
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
work=${OPENZAP_FLATPAK_WORK:-$HOME/.cache/openzap-flatpak}
app=io.github.bolthp.OpenZap
bundle=${1:-$root/openzap.flatpak}

"$root/scripts/flatpak-cargo-sources.sh"
flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
# --disable-rofiles-fuse: it only guards modules against overwriting each
# other's files, and its FUSE mount fails inside the Builder app on WSL.
flatpak run org.flatpak.Builder --disable-rofiles-fuse --user --install-deps-from=flathub --force-clean --ccache \
    --state-dir="$work/state" --repo="$work/repo" \
    "$work/build" "$root/flatpak/$app.yml"
flatpak build-bundle --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo \
    "$work/repo" "$bundle" "$app"
echo "bundle: $bundle"
echo "install: flatpak install --user $bundle"
