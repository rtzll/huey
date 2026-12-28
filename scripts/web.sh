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
out=$(mktemp -d target/.site.XXXXXX)
trap 'rm -rf "$out"' EXIT
wasm-bindgen --target web --no-typescript --remove-name-section --out-dir "$out" --out-name huey \
    target/wasm/wasm32-unknown-unknown/web/huey.wasm
gzip -nf -9 "$out/huey_bg.wasm"
cp web/index.html web/social.jpg web/favicon.svg web/glasshouse.png assets/huey.png assets/menu/perch.svg "$out/"
cp docs/showcase.mp4 "$out/huey.mp4"
fonts=$(cargo metadata --locked --format-version 1 --filter-platform wasm32-unknown-unknown | python3 -c '
import json,sys,pathlib
print(next(pathlib.Path(p["manifest_path"]).parent / "assets"
           for p in json.load(sys.stdin)["packages"] if p["name"]=="rune-text-fonts"))')
cp "$fonts"/web/Inter-*.ttf "$fonts"/*-LICENSE.txt "$out/"

# Stamp deterministic 16-hex content hashes into index.html for cache busting.
python3 - "$out" <<'PY'
import hashlib, pathlib, sys

out = pathlib.Path(sys.argv[1])
html_path = out / "index.html"
html = html_path.read_text("utf-8")
for name in ("huey.js", "huey_bg.wasm.gz", "huey.png", "glasshouse.png"):
    digest = hashlib.sha256((out / name).read_bytes()).hexdigest()[:16]
    needle = f"./{name}"
    assert needle in html, f"missing {needle} in web/index.html"
    html = html.replace(needle, f"./{name}?v={digest}")
html_path.write_text(html, "utf-8")
PY

wasm_bytes=$(wc -c < "$out/huey_bg.wasm.gz" | tr -d ' ')
if [ "$wasm_bytes" -gt 26214400 ]; then
    echo "Compressed WebAssembly exceeds the 25 MiB asset limit ($wasm_bytes bytes)." >&2
    exit 1
fi
if [ -d target/site ]; then
    mv target/site "$out.previous"
fi
mv "$out" target/site
if [ -d "$out.previous" ]; then
    rm -rf "$out.previous"
fi
echo "Built target/site (huey_bg.wasm.gz: $wasm_bytes bytes). Serve on localhost or HTTPS"
