#!/usr/bin/env bash
# Gera dist/premind-linux (musl estático) e, se o mingw estiver instalado, dist/premind-windows.exe.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p dist

# Copia por um arquivo temporário e renomeia: funciona mesmo com o executável antigo aberto.
publish() {
  cp "$1" "$2.tmp"
  strip "$2.tmp" 2>/dev/null || x86_64-w64-mingw32-strip "$2.tmp"
  mv -f "$2.tmp" "$2"
}

CC_x86_64_unknown_linux_musl="$(command -v musl-gcc || echo gcc)" \
  cargo build --locked --release --target x86_64-unknown-linux-musl
publish target/x86_64-unknown-linux-musl/release/premind dist/premind-linux

if command -v x86_64-w64-mingw32-gcc >/dev/null; then
  CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc \
    cargo build --locked --release --target x86_64-pc-windows-gnu
  publish target/x86_64-pc-windows-gnu/release/premind.exe dist/premind-windows.exe
else
  echo "mingw ausente: instale mingw64-gcc e mingw64-winpthreads-static para gerar o .exe"
fi
ls -lh dist
