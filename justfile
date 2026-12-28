set shell := ["sh", "-eu", "-c"]

# List available tasks.
default:
    @just --list

# Format check, clippy, native tests, and wasm32 type check.
check: fmt clippy test wasm-check

# Verify Rust formatting.
fmt:
    cargo fmt --check

# Run Clippy with warnings denied.
clippy:
    cargo clippy --locked --all-targets -- -D warnings

# Run all unit, Metal, and Tear property/DST tests.
test:
    cargo test --locked

# Check the browser WebAssembly target.
wasm-check:
    cargo check --locked --target wasm32-unknown-unknown

# Build the static glasshouse web bundle in target/site.
web:
    ./scripts/web.sh

# Dry-run Cloudflare Workers deployment from target/site.
deploy-dry-run: web
    npx cf deploy target/site --dry-run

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
