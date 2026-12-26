#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
MODS_BASE="${PENGVIN_MODS_DIR:-$HOME/.local/share/PengVIn/mods}"
MOD_DIR="$MODS_BASE/booty-bang-buzz-mod"
OLD_DATA_CFG="$MODS_BASE/.pengvin/data/butt-vi/butt-vi.toml"
NEW_DATA_DIR="$MODS_BASE/.pengvin/data/booty-bang-buzz-mod"

echo "==> Building booty-bang-buzz-mod (release, locked)"
cargo build --release --locked --manifest-path "$ROOT/Cargo.toml"

echo "==> Installing to $MOD_DIR"
mkdir -p "$MOD_DIR"
cp "$ROOT/mod.toml" "$MOD_DIR/mod.toml"
cp "$ROOT/target/release/libbooty_bang_buzz_mod.so" "$MOD_DIR/libbooty_bang_buzz_mod.so"
cp "$ROOT/LICENSE" "$MOD_DIR/LICENSE"
cp "$ROOT/README.md" "$MOD_DIR/README.md"

if [ -f "$OLD_DATA_CFG" ] && [ ! -f "$NEW_DATA_DIR/booty-bang-buzz-mod.toml" ]; then
    echo "==> Migrating existing settings from $OLD_DATA_CFG"
    mkdir -p "$NEW_DATA_DIR"
    cp "$OLD_DATA_CFG" "$NEW_DATA_DIR/booty-bang-buzz-mod.toml"
fi

echo "Installed Booty Bang Buzz Mod to $MOD_DIR"
echo "Note: mod.toml ships with enabled = false; enable Booty Bang Buzz Mod in the PengVIn launcher when ready."
if [ -d "$MODS_BASE/butt-vi" ]; then
    echo "Note: previous install found at $MODS_BASE/butt-vi — disable or remove it in PengVIn so both don't load together."
fi
