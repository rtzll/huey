#!/bin/bash
# Record the glasshouse once for the README and the full-resolution social clip.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p target docs
cargo build --locked --release --features record
python3 scripts/showcase.py > target/showcase.json
python3 scripts/showcase.py --gestures > target/gestures.json
python3 scripts/showcase.py --card > target/card.json
target/release/huey --glasshouse --size 960x540 --script target/card.json \
    --snap target/card.png --scale 3 --at 0.95
ffmpeg -v error -y -i target/card.png -vf 'scale=1200:675:flags=lanczos,crop=1200:630:0:6' \
    -frames:v 1 -pix_fmt yuvj444p -q:v 2 web/social.jpg

record() {
    target/release/huey --glasshouse --size 960x540 --fps 60 \
        --script "target/$1.json" --video "target/$1.mp4" --duration "$2" --scale "$3"
}

record showcase 10 2
# Keep the original H.264 frames and move the index ahead of them for playback.
ffmpeg -v error -y -i target/showcase.mp4 -an -c:v copy -movflags +faststart docs/showcase.mp4
record gestures 30 1

python3 - <<'PY'
from pathlib import Path
from subprocess import run
from tempfile import TemporaryDirectory


def loop(name, fps, filters):
    with TemporaryDirectory(dir="target") as directory:
        run(["ffmpeg", "-v", "error", "-i", f"target/{name}.mp4",
             "-filter_complex", f"fps={fps}," + filters, directory + "/%04d.png"], check=True)
        frames = sorted(Path(directory).glob("*.png"))
        run(["img2webp", "-loop", "0", "-lossy", "-q", "76", "-m", "4",
             "-d", str(1000 // fps), *frames, "-o", f"docs/{name}.webp"], check=True)


loop("showcase", 25, "scale=864:486:flags=lanczos")
# Keep the ledge, excluding the wordmark above and the palette below.
loop("gestures", 20, "crop=450:268:82:130,scale=430:256:flags=lanczos,split=4[a][b][c][d];"
     "[a]trim=start=0:duration=6,setpts=PTS-STARTPTS[back];"
     "[b]trim=start=8:duration=6,setpts=PTS-STARTPTS[lift];"
     "[c]trim=start=16:duration=6,setpts=PTS-STARTPTS[tail];"
     "[d]trim=start=24:duration=6,setpts=PTS-STARTPTS[nap];"
     "[back][lift][tail][nap]xstack=inputs=4:shortest=1:"
     "layout=0_0|434_0|0_260|434_260:fill=0xfffbf4")
PY
