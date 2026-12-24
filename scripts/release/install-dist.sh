#!/usr/bin/env bash
# Installs the version of dist that Cargo.toml names.
set -euo pipefail
version=$(sed -nE 's/^cargo-dist-version = "([^"]+)"/\1/p' "$(dirname "$0")/../../Cargo.toml")
test -n "$version"
curl --proto '=https' --tlsv1.2 -LsSf "https://github.com/axodotdev/cargo-dist/releases/download/v${version}/cargo-dist-installer.sh" | sh
if [ -n "${GITHUB_PATH:-}" ]; then echo "$HOME/.cargo/bin" >> "$GITHUB_PATH"; fi
