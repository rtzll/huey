set shell := ["sh", "-eu", "-c"]

# List available tasks.
default:
    @just --list

alias clippy := lint
alias deploy-dry-run := dry-run

# Install the pinned Rust toolchain, crates, wasm-bindgen CLI and npm packages.
setup:
    rustup toolchain install
    cargo fetch --locked
    version="$(awk '/^name = "wasm-bindgen"$/ {getline; gsub(/"/,"",$3); print $3; exit}' Cargo.lock)"; [ "$(target/tools/bin/wasm-bindgen --version 2>/dev/null || true)" = "wasm-bindgen $version" ] || cargo install wasm-bindgen-cli --version "$version" --locked --force --root target/tools
    npm ci

# Format check, Clippy, native tests, and wasm32 type check.
check: fmt-check lint test wasm-check

# Format Rust sources.
fmt:
    cargo fmt

# Check Rust formatting without modifying files.
fmt-check:
    cargo fmt --check

# Run Clippy with warnings denied.
lint:
    cargo clippy --locked --all-targets -- -D warnings

# Run all unit, Metal, and Tear property/DST tests with a fixed property seed.
test:
    PBT_SEED="${PBT_SEED:-42}" cargo test --locked

# Run only the Tear properties, with far more cases.
stress seed="1" runs="1000":
    PBT_SEED={{quote(seed)}} PBT_MAX_RUNS={{quote(runs)}} cargo test --locked tear::

# Build the optimized native app binary.
build:
    cargo build --locked --release

# Check the browser WebAssembly target.
wasm-check:
    cargo check --locked --target wasm32-unknown-unknown

# Build the static glasshouse web bundle in target/site.
web:
    ./scripts/web.sh

# Dry-run Cloudflare Workers deployment from target/site.
dry-run: web
    npm run dry-run

# Launch the macOS desktop overlay.
run:
    cargo run --locked

# Launch the interactive glasshouse window natively.
glasshouse:
    cargo run --locked -- --glasshouse

# Launch the studio window natively.
studio:
    cargo run --locked -- --studio

# Build and sign target/Huey.app.
bundle:
    ./scripts/bundle.sh
