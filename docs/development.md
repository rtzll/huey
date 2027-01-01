# Developing Huey

[Build the Mac app](../README.md#build-on-macos) · [Glasshouse](#the-glasshouse) · [Recordings](#recordings) · [Tests](#tests-and-performance)

## Desktop

The first build fetches the Rune revision pinned in `Cargo.toml`. The [bundle script](../scripts/bundle.sh) uses `rsvg-convert` and macOS `iconutil` for the icon and applies an ad hoc signature. The app is built for local use. It isn’t notarized.

Rune hosts the desktop overlay. A custom WGSL pass animates an articulated side view with a transparent ImageGen texture. The jaw hinges open, a curved mesh carries the tongue to the sample, and pigment spreads from throat to tail while preserving the pale markings and scale highlights. The eye projects a rotating sphere through a closing lid.

The Mac app uses AppKit’s `NSColorSampler` and converts the result to sRGB. Huey checks the pointer location for proximity and aiming. He doesn’t record the screen. He stays on the primary display. A pick on another screen can still return a color, though the tongue stops at the primary display’s edge.

After about 12 seconds away from the pointer, Huey dozes until you approach. Putting him to sleep with the moon stops proximity checks. About 11 seconds into a nap, watch his toes and scales. Reduce Motion skips the strike and applies the new color directly.

A background thread saves the latest position, palette, and selection by atomically replacing `~/Library/Application Support/Huey/desktop.json`. Normal quit waits for the last save. Reopening Huey leaves the clipboard alone. Studio mode, recordings, and the smoke check leave your desktop state alone.

## The glasshouse

In the glasshouse, click or tap one of five colored drops. Huey catches it and copies the hex code. Try violet to add a fifth swatch, then click a saved color to bring it back. The browser remembers your palette and selection locally when storage is available.

Preview the scene on macOS with `cargo run --locked -- --glasshouse`. To run the interactive website locally, you’ll need Python 3 and gzip. Install the WebAssembly target and the version of `wasm-bindgen-cli` pinned in `Cargo.lock` on your first build.

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked --root target/tools
scripts/web.sh
python3 -m http.server 4187 --bind 127.0.0.1 --directory target/site
```

Open [the local glasshouse](http://127.0.0.1:4187/) in a WebGPU browser. Use localhost or HTTPS. The page streams the compressed WebAssembly module into the compiler. If WebGPU is unavailable, the page offers the [glasshouse film](showcase.mp4). With JavaScript disabled, the poster links directly to the film.

## Cloudflare deployment

Use the Node.js version in `.node-version` and the WebAssembly tools above. The [Cloudflare configuration](../cloudflare.config.ts) serves only `target/site`. If you deploy your own copy, update the Worker name and domain there and change the canonical and social URLs in [the page](../web/index.html).

```sh
npm ci
just dry-run
```

`just dry-run` builds `target/site` and runs the pinned Cloudflare CLI without publishing.

When ready to publish, sign in with `npm exec -- cf auth login` if needed and run `npm run deploy`. Check the HTTPS page on desktop and mobile, pick a drop, and reload to check the saved palette. Check that `/social.jpg` returns the 1200 × 630 JPEG and that the video plays with WebGPU disabled.

## Recordings

Run `bash scripts/record-demo.sh` to regenerate the ten-second MP4, both animated WebP previews, and the Open Graph image. The script uses Python 3, FFmpeg, and `img2webp` from libwebp. [Scripted pointer movements](../scripts/showcase.py) drive the glasshouse controls on Rune’s virtual clock. An in-memory clipboard handles copy confirmation. The four close-ups play together in a six-second loop.

For the studio close-up, run `cargo run --locked -- --studio` and click a drop. Each drop has a fixed pigment. The interactive studio copies the hex value. To record the studio film or the desktop nap preview, run the following commands.

```sh
cargo run --locked --release --features record -- --film --video docs/huey.mp4 --fps 60 --duration 10.1 --scale 2
cargo run --locked -- --desk --script scripts/nap.json --video target/nap.mp4 --fps 60 --duration 6 --scale 2 --pointer
```

## Tests and performance

[`rust-toolchain.toml`](../rust-toolchain.toml) selects the Rust version CI uses. With [just](https://github.com/casey/just), rustup, the Xcode Command Line Tools, Python 3 and the Node.js version in `.node-version` installed, `just setup` fetches the toolchain, crates, `wasm-bindgen-cli` and npm packages.

```sh
just check   # format check, Clippy, tests with PBT_SEED=42, wasm check
just fmt     # apply formatting
cargo run --locked -- --smoke
```

CI runs the `just check` steps on Linux with a [stand-in](../src/sampler_stub.rs) for the AppKit calls. Run `just check` on a Mac before pushing. The [macOS workflow](../.github/workflows/macos.yml) repeats the lints and tests on a hosted Mac for version tags or by hand with `gh workflow run macos.yml`.

On macOS, the test suite renders the glasshouse offscreen and checks the chameleon and background separately. Run `MTL_DEBUG_LAYER=1 cargo test --locked metal_renders` to validate the shader bindings.

The debug smoke check briefly presents a native overlay, exercises dragging, sleep and wake, simulates a catch, then verifies a final save on quit using a temporary directory. It leaves the system picker and clipboard alone.

The [Tear properties](../src/tear.rs) cover swatch selection and restoration, drag cancellation and display bounds, sleep and wake, sampling, and clipboard behavior. They also check that the tapped glasshouse drop, tongue target, and copied pigment agree across viewport sizes and rotation. [Tear](https://github.com/anomalyco/tear) prints a minimized input and a `PBT_REPLAY` command on failure. Local examples live in the ignored `.tear-failures/` directory.

Run 1,000 cases per property with a repeatable seed (`just stress 42`; a second argument changes the count), or time the interaction thread over 2,000 selections and check the final saved color separately.

```sh
just stress 42
PBT_SEED=42 PBT_MAX_RUNS=1000 PBT_STATS=1 cargo test --locked tear:: -- --nocapture --test-threads=1
cargo test --locked --release --features record desktop::tests::save_latency -- --ignored --nocapture
```
