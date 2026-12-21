# Huey

Huey is a chameleon that lives on your Mac. Pick a pixel anywhere on your screen and he catches it with his tongue, changes color, and copies the sRGB hex code to your clipboard. Built in Rust with [Rune](https://github.com/anomalyco/rune).

[![Huey catches a blue drop, copies its hex code, catches coral, then returns to a saved green swatch.](docs/showcase.webp)](docs/showcase.mp4)

[Watch in 1080p60](docs/showcase.mp4) · [Build on macOS](#build-on-macos) · [Controls](#controls) · [Development](docs/development.md)

The demo takes place in a glasshouse with five colored drops. The Mac app uses the same chameleon on your desktop and can sample colors from any app.

## Build on macOS

You’ll need Rust 1.99.1 or later, the Xcode Command Line Tools, and `rsvg-convert` for the app icon (`brew install librsvg`). From the project directory, build and open the locally signed app.

```sh
./scripts/bundle.sh
open target/Huey.app
```

Huey appears near the bottom left of your primary display. Click him or press **Control + Shift + H**, then click a pixel with the macOS loupe. Press **Escape** to cancel. You can also choose **Pick a Color** from the chameleon in the menu bar.

To try Huey without building the app bundle, run `cargo run --locked`. This skips the icon tools.

## Controls

| Action | How |
| --- | --- |
| Copy the current color again | Click the hex code. |
| Bring back a color | Click a swatch. Huey wears it and copies its hex. The selection ring moves and the swatches stay in order. |
| Move Huey | Drag him by his head or body. Watch his feet when you let go. |
| Put him to sleep | Move close and click the moon. Click Huey or the sun to wake him. |

Huey keeps the last six colors, newest first. He remembers his spot, palette, and selection when you quit. Hovering over a swatch catches his eye and leaves the clipboard alone.

## A few things to try

[![Four views of Huey. Green Huey closes his eye for a back rub, coral Huey dangles from the pointer, blue Huey curls his tail, and gold Huey takes a nap.](docs/gestures.webp)](docs/gestures.mp4)

Slowly trace his back, pick him up, wiggle the pointer inside his curled tail, or let him nap. For a little surprise, draw a small circle just in front of his nose without clicking.

[Watch all ten gestures with instructions](docs/gestures.mp4) · [See the tongue and scales up close](docs/huey.mp4)

## License

[MIT](LICENSE)
