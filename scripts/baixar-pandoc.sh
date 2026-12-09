#!/usr/bin/env bash
# Baixa o pandoc oficial (github.com/jgm/pandoc) para embutir no app.
# Uso: scripts/baixar-pandoc.sh <target-triple>   (ex.: x86_64-unknown-linux-gnu)
# Resultado: crates/app/binaries/word2typ-pandoc-<triple>[.exe], o nome que o Tauri
# espera para um "sidecar" (bundle.externalBin em tauri.release.conf.json).
set -euo pipefail

# Mesma versão dos gabaritos de teste (tests/gabaritos/PANDOC_VERSION).
VERSAO="$(sed -n 's/^pandoc //p' "$(dirname "$0")/../tests/gabaritos/PANDOC_VERSION")"
TRIPLE="${1:?informe o target triple}"
DESTINO="$(cd "$(dirname "$0")/.." && pwd)/crates/app/binaries"

case "$TRIPLE" in
  x86_64-unknown-linux-gnu)  ARQ="linux-amd64.tar.gz" ;;
  aarch64-unknown-linux-gnu) ARQ="linux-arm64.tar.gz" ;;
  x86_64-apple-darwin)       ARQ="x86_64-macOS.zip" ;;
  aarch64-apple-darwin)      ARQ="arm64-macOS.zip" ;;
  x86_64-pc-windows-msvc)    ARQ="windows-x86_64.zip" ;;
  *) echo "alvo sem pandoc oficial: $TRIPLE" >&2; exit 1 ;;
esac

TMP="$(mktemp -d)"
curl -fsSL -o "$TMP/pandoc.$ARQ" \
  "https://github.com/jgm/pandoc/releases/download/$VERSAO/pandoc-$VERSAO-$ARQ"
case "$ARQ" in
  *.tar.gz) tar -xzf "$TMP/pandoc.$ARQ" -C "$TMP" ;;
  *.zip)
    if command -v unzip >/dev/null; then unzip -q "$TMP/pandoc.$ARQ" -d "$TMP"
    else 7z x -y -o"$TMP" "$TMP/pandoc.$ARQ" >/dev/null; fi ;;
esac

EXT=""; [[ "$TRIPLE" == *windows* ]] && EXT=".exe"
BIN="$(find "$TMP" -type f -name "pandoc$EXT" | head -n1)"
mkdir -p "$DESTINO"
cp "$BIN" "$DESTINO/word2typ-pandoc-$TRIPLE$EXT"
chmod +x "$DESTINO/word2typ-pandoc-$TRIPLE$EXT"
rm -rf "$TMP"
echo "pandoc $VERSAO -> $DESTINO/word2typ-pandoc-$TRIPLE$EXT"
