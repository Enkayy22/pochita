#!/bin/bash
# Pochita installer — builds the app, installs it, and wires up Claude Code hooks.
set -euo pipefail
cd "$(dirname "$0")"

echo "🐶 Installing Pochita..."

# ── toolchain checks ──
command -v node >/dev/null || { echo "✗ node not found — install Node.js 18+ first"; exit 1; }
if ! command -v cargo >/dev/null; then
  [ -f "$HOME/.cargo/env" ] && source "$HOME/.cargo/env"
fi
command -v cargo >/dev/null || {
  echo "✗ Rust not found — install it with:"
  echo "  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"
  exit 1
}

# ── build ──
npm install
node scripts/gen-placeholder-sprites.js
node scripts/gen-sounds.js
npx tauri build

# ── install app ──
APP="src-tauri/target/release/bundle/macos/Pochita.app"
rm -rf /Applications/Pochita.app
cp -R "$APP" /Applications/
echo "✓ Pochita.app → /Applications"

# ── install CLI + hooks ──
chmod +x cli/pochita.js
node cli/pochita.js install-hooks

open /Applications/Pochita.app
echo ""
echo "✓ Done. Pochita is running — ⌥-drag her over your terminal's corner."
echo "  She reacts to NEW Claude Code sessions (hooks load at session start)."
echo "  Controls live in the menu bar icon. Uninstall hooks: node cli/pochita.js uninstall-hooks"
