# 4. A laptop-style desktop on each Bot's screen

Status: accepted, 2026-11-16

## Context

A Bot's screen was Openbox on a black background. When the user took control they could not find windows, files or downloads, and Chrome saved downloads into one hidden folder shared by every Bot.

## Decision

- Each screen runs `bot-desktop`: Openbox for windows, lxpanel as a Windows-style taskbar with a Start menu, PCManFM for the wallpaper, desktop icons and file manager. These are the LXDE parts: GTK, no compositor, about 130 MB per screen. XFCE and LXQt look similar but use more memory, and the server runs up to 3 screens on 8 GB.
- Each Bot gets `WORKSPACE_DIR/Bots/<name>` with `Desktop`, `Downloads`, `Documents`, `Projects`. agent-browser saves downloads there. The shared workspace stays the Bots' working folder.
- Each desktop gets its own settings folder, so screens never share config files. Inside the desktop, `HOME` is the Bot's folder so "Home" in the file manager is the right place; the browser and terminal launchers put the real home back.
- Shell scripts, not Rust: this is install-time configuration of other programs, like `install-computer.sh`.

## Consequences

- The user can browse, open, and delete files, and see downloads, while in control.
- Renaming a Bot starts a new folder.
- Trash is per Bot (`DATA_DIR/bots/<id>/desktop/data/Trash`) and is not emptied automatically.
