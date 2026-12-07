---
name: Knowledge work
version: 1.0
needs: Ubuntu 22.04 or 24.04, 3 GB free disk
time: about 15 minutes (estimate)
disk: about 1.2 GB (estimate; the last step measures what it really used)
cost: $0 for the tools. AI use is paid to the AI company, as today.
upkeep: none
level: free
---
Installs office, PDF and scan-reading tools so your Bots make proper documents, sheets and slides. Undo removes the tools. Files your Bots made are kept. All numbers here are estimates until measured on a fresh server: step 5 measures the disk this pack really used.

## Step 1: Check the space
risk: safe
ask: I will check that you have enough free disk and remember how much is used now, so I can measure the tools later.
run:
  [ "$(df -k --output=avail / | tail -1)" -ge 3000000 ] || { echo "Less than 3 GB of disk is free." >&2; exit 1; }
  df -k --output=used / | tail -1 | tr -d ' ' > "$VB_RESULT_DIR/disk-before.kb"
  df -h /
check: test -s "$VB_RESULT_DIR/disk-before.kb"
undo: none

## Step 2: Install the office tools
risk: safe
ask: I will install the system's own office tools: documents, sheets and slides, and a converter.
time-limit: 40 minutes
run:
  apt-get install -y --no-install-recommends libreoffice-writer libreoffice-calc libreoffice-impress pandoc
check: command -v soffice && command -v pandoc
undo: apt-get remove -y libreoffice-writer libreoffice-calc libreoffice-impress pandoc

## Step 3: Install the PDF and scan tools
risk: safe
ask: I will install tools that read PDFs and scanned pages, in English and Spanish.
time-limit: 40 minutes
run:
  apt-get install -y --no-install-recommends poppler-utils qpdf ghostscript tesseract-ocr tesseract-ocr-spa ocrmypdf
check: command -v pdftotext && command -v tesseract && command -v ocrmypdf
undo: apt-get remove -y poppler-utils qpdf ghostscript tesseract-ocr tesseract-ocr-spa ocrmypdf

## Step 4: Install the fonts
risk: safe
ask: I will install fonts that look like the ones Word and Excel use, so documents keep their look.
run:
  apt-get install -y --no-install-recommends fonts-crosextra-carlito fonts-crosextra-caladea fonts-liberation2 fonts-noto-core
check: fc-list | grep -qi carlito
undo: apt-get remove -y fonts-crosextra-carlito fonts-crosextra-caladea fonts-liberation2 fonts-noto-core

## Step 5: Measure the disk used
risk: safe
ask: I will measure how much disk these tools used and show you the number.
run:
  [ -s "$VB_RESULT_DIR/disk-before.kb" ] || { echo "Step 1 was skipped, so there is nothing to compare with." >&2; exit 1; }
  B=$(cat "$VB_RESULT_DIR/disk-before.kb")
  A=$(df -k --output=used / | tail -1 | tr -d ' ')
  printf '{"disk_added_mb":%s,"estimate_mb":1200}\n' "$(( (A - B) / 1024 ))" | tee "$VB_RESULT_DIR/measured.json"
check: test -s "$VB_RESULT_DIR/measured.json"
undo: none
