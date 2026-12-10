#!/usr/bin/env bash
# Gera e assina dist/premind-linux (musl estático) e, se o mingw estiver instalado, dist/premind-windows.exe.
# A assinatura usa a chave de ~/.config/premind-release (crie uma vez com: cargo run --example release -- keygen).
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p dist

if [ ! -s release-pubkey.txt ]; then
  echo "Falta release-pubkey.txt. Rode uma vez: cargo run --example release -- keygen"
  exit 1
fi
VERSION=${VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)}
# Builds de release se atualizam sozinhas; as de desenvolvimento não.
export PREMIND_DIST=1

# Copia por um arquivo temporário e renomeia: funciona mesmo com o executável antigo aberto.
publish() {
  cp "$1" "$2.tmp"
  strip "$2.tmp" 2>/dev/null || x86_64-w64-mingw32-strip "$2.tmp"
  mv -f "$2.tmp" "$2"
  cargo run -q --release --example release -- sign "$3" "$VERSION" "$2"
}

CC_x86_64_unknown_linux_musl="$(command -v musl-gcc || echo gcc)" \
  cargo build --locked --release --target x86_64-unknown-linux-musl
publish target/x86_64-unknown-linux-musl/release/premind dist/premind-linux linux

if command -v x86_64-w64-mingw32-gcc >/dev/null; then
  CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc \
    cargo build --locked --release --target x86_64-pc-windows-gnu
  publish target/x86_64-pc-windows-gnu/release/premind.exe dist/premind-windows.exe windows
else
  echo "mingw ausente: instale mingw64-gcc e mingw64-winpthreads-static para gerar o .exe"
fi
ls -lh dist
