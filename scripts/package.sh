#!/usr/bin/env bash
# Pacotes da release em dist/, a partir das builds do scripts/build-dist.sh. Local e CI usam este script.
#   scripts/package.sh deb | rpm | aur | msi | macos | brew   (rpm também gera o .src.rpm do COPR)
# VERSION vem do Cargo.toml; o CI passa a versão do bump.
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION=${VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)}
LINUX_BIN=dist/premind-linux
WINDOWS_BIN=dist/premind-windows.exe
MACOS_BIN=dist/premind-macos
MACOS_TAR="dist/premind-$VERSION-macos-universal.tar.gz"
mkdir -p dist

need() { command -v "$1" >/dev/null || { echo "faltando '$1': $2" >&2; exit 1; }; }
built() { [ -f "$1" ] || { echo "falta $1: rode antes $2" >&2; exit 1; }; }

deb() {
  need cargo-deb "cargo install cargo-deb"
  built "$LINUX_BIN" scripts/build-dist.sh
  cargo deb --no-build --no-strip --deb-version "$VERSION" --output "dist/premind_${VERSION}_amd64.deb"
}

# .rpm e .src.rpm (o COPR recompila o .src.rpm).
rpm() {
  need rpmbuild "sudo dnf install rpm-build (ou apt install rpm)"
  built "$LINUX_BIN" scripts/build-dist.sh
  local top
  top=$(mktemp -d)
  mkdir -p "$top/SOURCES" "$top/SPECS"
  cp "$LINUX_BIN" "$top/SOURCES/"
  sed "s/@VERSION@/$VERSION/" packaging/rpm/premind.spec > "$top/SPECS/premind.spec"
  rpmbuild --quiet --define "_topdir $top" --define "dist %{nil}" --target x86_64 -ba "$top/SPECS/premind.spec"
  find "$top/RPMS" "$top/SRPMS" -name '*.rpm' -exec cp {} dist/ \;
  rm -rf "$top"
}

# PKGBUILD do AUR (premind-bin) com a versão; as somas o deploy calcula.
aur() {
  mkdir -p dist/aur
  sed "s/@VERSION@/$VERSION/" packaging/aur/PKGBUILD > dist/aur/PKGBUILD
}

# MSI para a máquina: precisa do WiX 3.
msi() {
  need candle "WiX 3 no Windows (choco install wixtoolset)"
  built "$WINDOWS_BIN" scripts/build-dist.sh
  mkdir -p target/wix
  candle -nologo -arch x64 -dVersion="$VERSION" -dExe="$PWD/$WINDOWS_BIN" \
    -out target/wix/premind.wixobj packaging/windows/premind.wxs
  light -nologo -spdb -out "dist/premind-$VERSION-x86_64.msi" target/wix/premind.wixobj
}

# macOS: binário universal (Apple Silicon + Intel). Só roda num Mac: precisa do SDK da Apple. A assinatura sai no Linux.
macos() {
  [ "$(uname -s)" = Darwin ] || { echo "o binário do macOS só builda num Mac (ou no runner macOS do CI)" >&2; exit 1; }
  rustup target add aarch64-apple-darwin x86_64-apple-darwin
  export PREMIND_DIST=1
  cargo build --locked --release --target aarch64-apple-darwin
  cargo build --locked --release --target x86_64-apple-darwin
  lipo -create -output "$MACOS_BIN" target/aarch64-apple-darwin/release/premind target/x86_64-apple-darwin/release/premind
  strip -x "$MACOS_BIN"
}

# Fórmula do Homebrew e o tarball que ela baixa.
brew() {
  built "$MACOS_BIN" "scripts/package.sh macos"
  local work sum
  work=$(mktemp -d)
  cp "$MACOS_BIN" "$work/premind"
  chmod +x "$work/premind"
  tar czf "$MACOS_TAR" -C "$work" .
  rm -rf "$work"
  sum=$(sha256sum "$MACOS_TAR" | cut -d' ' -f1)
  mkdir -p dist/brew
  sed "s/@VERSION@/$VERSION/g; s/@SHA256@/$sum/" packaging/homebrew/premind.rb > dist/brew/premind.rb
}

[ $# -ge 1 ] || { sed -n '2,4p' "$0"; exit 1; }
for cmd in "$@"; do
  case $cmd in
    deb | rpm | aur | msi | macos | brew) "$cmd" ;;
    *) echo "artefato desconhecido: $cmd" >&2; exit 1 ;;
  esac
done
ls -lh dist
