#!/usr/bin/env bash
# Gera crates/app/licencas/rust-crates.txt (licenças das dependências Rust).
# Requer: cargo install cargo-about --locked --features cli
set -euo pipefail
cd "$(dirname "$0")/.."
cargo about generate --manifest-path crates/app/Cargo.toml -c about.toml \
  scripts/licencas-rust.hbs -o crates/app/licencas/rust-crates.txt
