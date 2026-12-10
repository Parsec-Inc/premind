#!/usr/bin/env bash
# Assina os binários de dist/ com o assinador já compilado; não compila nada enquanto a chave está disponível.
# A chave fica em ~/.config/premind-release (crie uma vez com: cargo run --example release -- keygen).
set -euo pipefail
cd "$(dirname "$0")/.."
VERSION=${VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)}
signer=target/release/examples/release
[ -x "$signer" ] || { echo "Falta o assinador. Rode: cargo build --release --example release"; exit 1; }
for name in linux windows.exe macos; do
  binary=dist/premind-$name
  if [ -f "$binary" ]; then "$signer" sign "${name%.exe}" "$VERSION" "$binary"; fi
done
