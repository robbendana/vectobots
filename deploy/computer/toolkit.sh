#!/bin/sh
# The Bots' toolkit: documents and PDFs, data, pictures, diagrams, slides, audio and video,
# browser automation, fonts and icons. Command-line tools use no memory until a Bot runs them.
# Run by install-computer.sh as root: toolkit.sh <user that runs botd>. Safe to rerun.
# Disk: about 5 GB in all (Office 0.5, Python and Whisper 1.5, Node and Playwright 1, Chrome 0.4, rest 1.5).
set -eu
BOT_USER=${1:?usage: toolkit.sh <user that runs botd>}
NODE_VERSION=v24.22.3   # LTS
PLAYWRIGHT_VERSION=1.65.1
MERMAID_VERSION=12.2.0
MARP_VERSION=4.5.1
LUCIDE_VERSION=1.73.0
DUCKDB_VERSION=1.5.6
WHISPER_VERSION=1.2.1   # faster-whisper
HERE=$(cd "$(dirname "$0")" && pwd)
SHARE=/opt/computer/share
export DEBIAN_FRONTEND=noninteractive
apt_get() { apt-get install -y -qq --no-install-recommends "$@" >/dev/null; }

echo "== Office, documents and PDFs"
apt_get libreoffice-writer libreoffice-calc libreoffice-impress libreoffice-gtk3 \
  pandoc poppler-utils qpdf ghostscript tesseract-ocr tesseract-ocr-spa ocrmypdf

echo "== Pictures, diagrams, audio and video"
apt_get imagemagick inkscape graphviz ffmpeg

echo "== Fonts (Calibri and Cambria look-alikes, design fonts, emoji)"
apt_get fonts-crosextra-carlito fonts-crosextra-caladea fonts-liberation2 fonts-inter fonts-roboto \
  fonts-open-sans fonts-lato fonts-ibm-plex fonts-firacode fonts-jetbrains-mono fonts-noto-core fonts-noto-color-emoji

echo "== Python with office and data libraries"
apt_get python3-venv python3-pip python3-docx python3-openpyxl python3-pandas python3-matplotlib \
  python3-reportlab python3-pypdf python3-pil python3-bs4 python3-requests python3-lxml csvkit
# No Ubuntu packages for these. yt-dlp from pip: Ubuntu's is too old for most sites.
/usr/bin/python3 -m pip install -q --break-system-packages --no-cache-dir --upgrade python-pptx yt-dlp youtube-transcript-api==1.2.5 "duckdb==$DUCKDB_VERSION"

echo "== Everyday command-line tools"
apt_get git jq sqlite3 ripgrep curl wget zip unzip p7zip-full xarchiver

echo "== DuckDB $DUCKDB_VERSION (SQL on CSV, Excel and Parquet files)"
curl -fsSL -o /tmp/duckdb.zip "https://github.com/duckdb/duckdb/releases/download/v$DUCKDB_VERSION/duckdb_cli-linux-amd64.zip"
unzip -oq /tmp/duckdb.zip -d /usr/local/bin && chmod 755 /usr/local/bin/duckdb && rm -f /tmp/duckdb.zip

echo "== Node.js $NODE_VERSION"
if ! node --version 2>/dev/null | grep -q "^$NODE_VERSION$"; then
  curl -fsSL "https://nodejs.org/dist/$NODE_VERSION/node-$NODE_VERSION-linux-x64.tar.xz" | tar -xJ -C /opt
  rm -rf /opt/node && mv "/opt/node-$NODE_VERSION-linux-x64" /opt/node
  for b in node npm npx corepack; do ln -sf "/opt/node/bin/$b" "/usr/local/bin/$b"; done
fi

echo "== Playwright, Mermaid, Marp, Lucide icons"
# Mermaid and Marp use the Bots' Chrome (bot-chrome), so they don't download their own.
# Playwright keeps its own headless Chromium for scripted jobs and page-shot screenshots.
install -m 755 "$HERE/bin/bot-chrome" "$HERE/bin/transcribe" "$HERE/bin/video-pack" "$HERE/bin/page-shot" "$HERE/bin/toolbox" /usr/local/bin/
mkdir -p "$SHARE" && install -m 644 "$HERE/puppeteer.json" "$HERE/toolbox.md" "$SHARE/"
PUPPETEER_SKIP_DOWNLOAD=1 /opt/node/bin/npm install -g --prefix /opt/node --silent --no-fund --no-audit "playwright@$PLAYWRIGHT_VERSION" \
  "@mermaid-js/mermaid-cli@$MERMAID_VERSION" "@marp-team/marp-cli@$MARP_VERSION" "lucide-static@$LUCIDE_VERSION"
for b in playwright mmdc marp; do ln -sf "/opt/node/bin/$b" "/usr/local/bin/$b"; done
ln -sfn /opt/node/lib/node_modules/lucide-static/icons "$SHARE/icons-lucide"
/opt/node/bin/playwright install-deps chromium >/dev/null
su - "$BOT_USER" -c "/opt/node/bin/playwright install chromium" >/dev/null
# Ubuntu blocks Chrome's sandbox for unprivileged users. Allow it for Playwright's Chromium only.
cat > /etc/apparmor.d/playwright-chromium <<'AA'
abi <abi/4.0>,
include <tunables/global>
profile playwright-chromium /home/*/.cache/ms-playwright/*/chrome-*/{chrome,headless_shell} flags=(unconfined) {
  userns,
  include if exists <local/playwright-chromium>
}
AA
! command -v apparmor_parser >/dev/null || apparmor_parser -r /etc/apparmor.d/playwright-chromium

echo "== Whisper speech to text (faster-whisper, small model, CPU)"
/usr/bin/python3 -m venv /opt/computer/whisper
/opt/computer/whisper/bin/pip install -q --no-cache-dir --upgrade "faster-whisper==$WHISPER_VERSION" "av>=15,<18"  # av 19 breaks faster-whisper
# Download the model now (about 500 MB), so the first transcript doesn't wait.
su - "$BOT_USER" -c "/opt/computer/whisper/bin/python -c 'from faster_whisper import WhisperModel; WhisperModel(\"small\", device=\"cpu\", compute_type=\"int8\")'" >/dev/null 2>&1 || echo "Whisper model download failed; it will download on first use."
