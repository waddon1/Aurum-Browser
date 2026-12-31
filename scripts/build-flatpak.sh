#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
MANIFEST="$ROOT/packaging/flatpak/io.github.waddon1.AurumBrowser.yml"
STAGE="$ROOT/packaging/flatpak/stage"
BUILD_DIR="$ROOT/.flatpak-builder"
REPO_DIR="$ROOT/.flatpak-repo"

command -v cargo >/dev/null || { echo "cargo is required" >&2; exit 1; }
command -v flatpak-builder >/dev/null || { echo "flatpak-builder is required" >&2; exit 1; }
command -v flatpak >/dev/null || { echo "flatpak is required" >&2; exit 1; }

cd "$ROOT"
if [[ ! -f Cargo.lock ]]; then
  cargo generate-lockfile
fi
cargo metadata --locked --format-version 1 > /dev/null
cargo build --release --locked -p aurum-browser

mkdir -p "$STAGE"
install -Dm0755 target/release/aurum-browser "$STAGE/aurum-browser"
install -Dm0644 packaging/flatpak/io.github.waddon1.AurumBrowser.desktop "$STAGE/io.github.waddon1.AurumBrowser.desktop"
install -Dm0644 packaging/flatpak/io.github.waddon1.AurumBrowser.metainfo.xml "$STAGE/io.github.waddon1.AurumBrowser.metainfo.xml"
install -Dm0644 packaging/flatpak/io.github.waddon1.AurumBrowser.svg "$STAGE/io.github.waddon1.AurumBrowser.svg"

flatpak remote-add --user --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo
flatpak install --user --noninteractive flathub org.freedesktop.Platform//26.08

flatpak-builder --user --force-clean --install-deps-from=flathub \
  --repo="$REPO_DIR" "$BUILD_DIR" "$MANIFEST"

flatpak build-bundle "$REPO_DIR" "$ROOT/AurumBrowser.flatpak" \
  io.github.waddon1.AurumBrowser stable

echo "Built $ROOT/AurumBrowser.flatpak"
echo "Install with: flatpak install --user ./AurumBrowser.flatpak"
