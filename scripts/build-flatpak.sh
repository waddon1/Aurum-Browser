#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
MANIFEST="$ROOT/packaging/flatpak/io.github.waddon1.FerrumBrowser.yml"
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
cargo build --release --locked -p ferrum-browser

mkdir -p "$STAGE"
install -Dm0755 target/release/ferrum-browser "$STAGE/ferrum-browser"
install -Dm0644 packaging/flatpak/io.github.waddon1.FerrumBrowser.desktop "$STAGE/io.github.waddon1.FerrumBrowser.desktop"
install -Dm0644 packaging/flatpak/io.github.waddon1.FerrumBrowser.metainfo.xml "$STAGE/io.github.waddon1.FerrumBrowser.metainfo.xml"
install -Dm0644 packaging/flatpak/io.github.waddon1.FerrumBrowser.svg "$STAGE/io.github.waddon1.FerrumBrowser.svg"

flatpak remote-add --user --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo
flatpak install --user --noninteractive flathub org.freedesktop.Platform//26.08

flatpak-builder --user --force-clean --install-deps-from=flathub \
  --repo="$REPO_DIR" "$BUILD_DIR" "$MANIFEST"

flatpak build-bundle "$REPO_DIR" "$ROOT/FerrumBrowser.flatpak" \
  io.github.waddon1.FerrumBrowser stable

echo "Built $ROOT/FerrumBrowser.flatpak"
echo "Install with: flatpak install --user ./FerrumBrowser.flatpak"
