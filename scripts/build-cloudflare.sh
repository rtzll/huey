#!/bin/sh
# Bootstrap Workers Builds on x86_64 Linux. Local builds use scripts/web.sh.
set -eu
cd "$(dirname "$0")/.."
mkdir -p target/tools/bin

download() {
    curl -fsSL --retry 3 "$1" -o "$2"
    printf '%s  %s\n' "$3" "$2" | sha256sum -c -
}

export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
if ! command -v rustup >/dev/null; then
    download https://static.rust-lang.org/rustup/archive/1.29.3/x86_64-unknown-linux-gnu/rustup-init \
        target/rustup-init b1c8cb14e30889e7e2999e6b69e62d9e9b9ffc0f4df8180564d306d9680e6c55
    chmod +x target/rustup-init
    target/rustup-init -y --no-modify-path --default-toolchain none
fi
export RUSTUP_TOOLCHAIN=1.100.1
rustup toolchain install "$RUSTUP_TOOLCHAIN" --profile minimal --target wasm32-unknown-unknown --no-self-update

# Use the release matching Cargo.lock instead of compiling the CLI on every push.
version=0.2.130
package="wasm-bindgen-$version-x86_64-unknown-linux-musl"
download "https://github.com/wasm-bindgen/wasm-bindgen/releases/download/$version/$package.tar.gz" \
    target/wasm-bindgen.tar.gz 9687f3bb551b9f66f37ed32a40d7913a00f7962db653054e56857bc306c3227f
tar -xzf target/wasm-bindgen.tar.gz -C target/tools/bin --strip-components=1 "$package/wasm-bindgen"
exec ./scripts/web.sh
