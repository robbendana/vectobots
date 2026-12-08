#!/usr/bin/env bash
# Builds two small test videos (English and Spanish, machine-made voice) from the speech samples next to this script.
# Usage: make-test-videos.sh <out-dir>   ->  <out-dir>/demo-en.mp4, demo-es.mp4, demo-silent.mp4
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"; OUT="${1:?out dir}"; mkdir -p "$OUT"
for l in en es; do
  D=$(ffprobe -v error -show_entries format=duration -of csv=p=0 "$HERE/speech-$l.ogg")
  ffmpeg -y -loglevel error -f lavfi -i "testsrc2=size=320x240:rate=10:duration=$D" -i "$HERE/speech-$l.ogg" -shortest -c:v libx264 -pix_fmt yuv420p -c:a aac "$OUT/demo-$l.mp4"
done
ffmpeg -y -loglevel error -f lavfi -i "testsrc2=size=320x240:rate=10:duration=6" -an -c:v libx264 -pix_fmt yuv420p "$OUT/demo-silent.mp4"
ls -la "$OUT"
