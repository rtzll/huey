#!/bin/sh
# Build the static glasshouse with the same Rune revision as the Mac app.
set -eu
cd "$(dirname "$0")/.."
export PATH="$PWD/target/tools/bin:$PATH"
version=$(awk '/^name = "wasm-bindgen"$/ {getline; gsub(/"/,"",$3); print $3; exit}' Cargo.lock)
if [ "$(wasm-bindgen --version 2>/dev/null || true)" != "wasm-bindgen $version" ]; then
    echo "Run cargo install wasm-bindgen-cli --version $version --locked --root target/tools" >&2
    exit 1
fi
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=~"
cargo build --bin huey --locked --profile web --target wasm32-unknown-unknown --target-dir target/wasm
out=target/site
mkdir -p "$out"
wasm-bindgen --target web --no-typescript --remove-name-section --out-dir "$out" --out-name huey \
    target/wasm/wasm32-unknown-unknown/web/huey.wasm
gzip -nf -6 "$out/huey_bg.wasm"
cp web/index.html web/social.jpg web/favicon.svg assets/menu/perch.svg "$out/"
cp docs/showcase.mp4 "$out/huey.mp4"
fonts=$(cargo metadata --locked --format-version 1 --filter-platform wasm32-unknown-unknown | python3 -c '
import json,sys,pathlib
print(next(pathlib.Path(p["manifest_path"]).parent / "assets"
           for p in json.load(sys.stdin)["packages"] if p["name"]=="rune-text-fonts"))')
cp "$fonts"/web/Inter-*.ttf "$fonts"/*-LICENSE.txt "$out/"
echo "Serve target/site on localhost or HTTPS"
