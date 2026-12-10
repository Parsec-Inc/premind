#!/usr/bin/env bash
# Gera dist/premind-linux (musl estático), dist/premind-windows.exe se o mingw estiver instalado, e o assinador.
# Para assinar em seguida: scripts/sign-dist.sh.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p dist

if [ ! -s release-pubkey.txt ]; then
  echo "Falta release-pubkey.txt. Rode uma vez: cargo run --example release -- keygen"
  exit 1
fi
# Builds de release se atualizam sozinhas; as de desenvolvimento não.
export PREMIND_DIST=1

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
cargo build -q --locked --release --example release
ls -lh dist
