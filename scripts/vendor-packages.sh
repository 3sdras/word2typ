#!/usr/bin/env bash
# Copia abntyp e ferrmat do GitHub para assets/packages/preview/<nome>/<versão>/.
# Decisão do projeto: usar sempre a versão mais recente do GitHub (branch main),
# mesmo antes de ela ser publicada no Typst Universe.
# Uso: scripts/vendor-packages.sh [ref-abntyp] [ref-ferrmat]
# As dependências (cetz, touying...) não são atualizadas aqui: veja VENDORED.md.
set -euo pipefail
cd "$(dirname "$0")/.."
DEST=assets/packages/preview
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
LOG=assets/packages/VENDORED.md
mkdir -p "$DEST"
echo "# Pacotes embutidos" > "$LOG"
echo >> "$LOG"
echo "Gerado por scripts/vendor-packages.sh. Não edite os pacotes à mão." >> "$LOG"
echo >> "$LOG"

vendor() {
  local name=$1 ref=$2
  git clone -q https://github.com/3sdras/$name "$TMP/$name"
  git -C "$TMP/$name" checkout -q "$ref"
  local version sha
  version=$(sed -n 's/^version *= *"\(.*\)"/\1/p' "$TMP/$name/typst.toml" | head -1)
  sha=$(git -C "$TMP/$name" rev-parse HEAD)
  rm -rf "$DEST/$name"
  mkdir -p "$DEST/$name/$version"
  cp -r "$TMP/$name/lib.typ" "$TMP/$name/typst.toml" "$TMP/$name/LICENSE" "$TMP/$name/src" "$DEST/$name/$version/"
  echo "- $name $version (commit $sha)" >> "$LOG"
  echo "$name $version $sha"
}

vendor abntyp "${1:-main}"
vendor ferrmat "${2:-main}"

cat >> "$LOG" <<'TXT'

## Dependências (copiadas do repositório typst/packages)

- cetz 0.4.0 (usado pelo ferrmat; pasta `gallery/` removida)
- oxifmt 1.0.0 (usado pelo cetz)
- touying 0.7.4 (usado pelo abntyp, modelo de slides)
- uniwarn 0.1.1 (usado pelo touying)

Este script não atualiza estas: se uma nova versão do abntyp/ferrmat pedir outra
versão, copie-a de https://github.com/typst/packages/tree/main/packages/preview
e atualize esta lista no script.
TXT
