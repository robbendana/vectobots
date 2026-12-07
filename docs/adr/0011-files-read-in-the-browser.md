# 0011: Zip, ODS and EPUB files are read in the browser

The in-app viewers (web/features/viewers.js) open ODS and EPUB by reading the zip, parsing XML and rebuilding the chapter in the browser, not in a Rust route.

- **Decision:** an accepted exception to Rust first. The viewers only display, and a hostile file then reaches one browser tab, not the server program.
- **Limits that make it true:** at most 25 MB to open, 20,000 zip entries, 200 MB of declared unpacked size across all entries, and 50 MB of bytes actually unpacked for each chapter or sheet shown (the counter restarts when a chapter opens). It counts every read, including reading the same entry again, and stops that page when reached. In an EPUB each picture is read once per chapter and its link is reused for every repeat, then freed when the chapter changes or the sheet closes. Tables stop at 1,000 columns, 100,000 rows and 2,000,000 cells; a book shows one chapter at a time. Over a limit the sheet says "This file is too big to open here. Use Download."
- **Safety:** chapter markup is rebuilt from an allow-list of tags and attributes; SVG pictures are shown from data: links (no origin of the app); links open with noopener noreferrer.
- **Pins:** saved before this build are a share of the frame; later pins are a share of the page. The server records the first start of this build once (setting `page_pins_from`, written by the server only; the settings route refuses it). A go-back leaves the row alone: pins made during a go-back can sit a little off.
