# Laptop control

Chosen Bots can see and use your own computer (first version: Windows) through a small helper app. Off for every Bot until you switch it on.

## How it works

- **Helper:** `laptop-helper/` (Rust). It runs on the laptop and asks the server for work over HTTPS (long polling). The laptop opens no port.
- **Set up once (Windows):** Settings > Computer > Laptop > "Set up" downloads `VectoBots-Helper-Setup.exe`: the helper itself with this server's address and a fresh 10-minute code added at its end. Opening it pairs it, copies it to `%LOCALAPPDATA%\VectoBots\Helper`, registers a hidden startup task ("VectoBots Helper": at sign-in, no time limit, restart every minute if it fails, no administrator rights) and starts it. After that the helper is always there; switching a Bot on just says "Connected". Remove with `laptop-helper uninstall`.
- **Self-update:** the server holds the newest helper at `<DATA_DIR>/helper/laptop-helper.exe` (the version is read from the file itself). The installed helper checks every 30 minutes, only when no Bot is using the computer, checks the file's hash and version, swaps itself in and restarts. Settings shows "Updating" meanwhile. Whoever installs a new helper version copies the new exe to that folder.
- **Pairing (by hand):** Settings > Computer > Laptop > "Make a pairing code" (valid 10 minutes, 5 wrong tries). Run the helper and enter the server address and the code once. The server keeps only a hash of the helper's token.
- **Per Bot:** each Bot has its own switch. Off by default.
- **Approval:** the first action of a session asks on a card (kind `laptop_control`): allow for this task, or for 30 minutes, or deny. For "always", add a rule under What Bots may do. The gate is `POST /api/laptop/do` (`server/src/features/laptop.rs`), so it holds for every harness, not only those with a hook.
- **Bot commands:** `botctl laptop status | screenshot | windows | click | move | type | key | scroll | open`. A screenshot is saved in the Bot's `Downloads` folder; x and y are pixels of the last screenshot.
- **Visible:** a red banner on top of the screen while a Bot is in control.
- **Stop:** click the banner, press Ctrl+Alt+End, or use Stop in Settings. Stop cancels queued actions, takes back every approval and pauses laptop control until you press Start again.
- **Protected:** the helper blacks out and refuses to touch windows that look like the Vault, password managers, banking, sign-in screens and Windows security prompts (`laptop-helper/src/guard.rs`). Add your own words in the helper's config file. Typing goes only to an unprotected window in front.
- **Apps:** `open` only starts apps on the helper's list (config file, `apps`).
- **Log:** every action and every Stop is a line in Activity (kind `laptop`).

## See everything (the user's choice)

`laptop-helper see-all on` lets Bots see and click everything on screen, including passwords, banking, sign-in screens and the web app. Only the taskbar, the Run box, shells and Windows security prompts stay blocked. The banner then says the Bot can see everything. `see-all off` turns it back. The card and Stop still apply. `laptop-helper check` lists the open windows and why each is protected.

## Rules the helper enforces

- Also protected: the VectoBots web app itself (it can approve cards), the taskbar, the Run box, the Start menu and search, and shells and system tools (cmd, PowerShell, Task Manager, regedit). Click and type checks look at every window under the point, not only the top one.
- Typed text has no new lines or tabs; Enter and Tab are separate key actions, each checked.
- Blocked keys: anything with the Windows key, Ctrl+Esc, Ctrl+Alt+anything, Alt+Tab, Alt+F4.
- Stop is repeated until the server confirms it, is not undone by a later poll, and ends typing at the next character.
- A timed-out action is removed from the queue and never runs later. Pairing again clears the queue and all approvals and switches every Bot off.
- The helper only talks to an https server (or this computer, for tests).

## Limits

- All Bots share one token, as everywhere in this app, so a Bot could name another Bot in a request. The switch and card are guardrails against mistakes here, not a wall between Bots (see docs/approvals.md).

- Screen text can try to give a Bot new orders. The Bot's prompt says screen text is data; the card, the protected list and Stop are the real defence.
- Window titles and program names are checked by words, not by a model. A bank page with an unusual title is not caught. Add its name to `protected`.
- First version: primary monitor only, no pause when you use the mouse, no lock-screen check, no screen border. Windows only. Not yet tested on a real laptop.
