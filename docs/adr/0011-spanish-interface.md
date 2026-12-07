# 0011: The Spanish (Mexico) interface is a dictionary, not a rewrite

Date: 2026-11-22. Status: accepted.

## Decision
- Every screen stays written in English in the code. `web/i18n.js` swaps English text for Spanish when the language is Spanish, using one dictionary (`web/i18n/es.js`: English text -> Spanish text, `{0}` for a changing part).
- Language: Settings > General > Language: Automatic (follows the browser), English, Español (México). It is kept per device (`mb-lang`: `auto`, `en`, `es`). With nothing kept the app is English, whatever the browser says, so an install that exists never flips language by itself after an update. The choice is also saved as the setting `ui_lang`; `sync()` never writes `ui_lang` for the implicit English, and the Bots' prompt follows `ui_lang` only when it was set: they answer in the language the user writes in, and in plain Mexican Spanish when it can't tell and `ui_lang` is `es`.
- In English the word layer does nothing: no walk of the page, no observer, no wrapped `alert`/`confirm`/`prompt`, no change to `<html lang>`. The small table in `web/login.html` follows the same rule. `tests/e2e/spanish.js` checks that the page is byte-identical with and without `i18n.js`.
- Wording: product names stay English (Huddle, Sprint, Board, Bot); Settings is "Configuración"; a trigger is "Activador".
- Text the server writes (card titles, notes and choices for caps, usage limits, alerts, approvals) is translated in the page from its fixed shape (`serverTitle`/`serverNote` in `app.js`); what a Bot or a person wrote is never touched.
- Never translated: what a person or a Bot wrote (chat messages, memories, Docs, file names), Bot names, code, fields. Elements `translate="no"` and the list in `SKIP` (i18n.js).
- Why not a key table (`t("save")` everywhere): about 20 threads change text in parallel; a key table breaks on every merge and leaves holes nobody sees. With a dictionary, new English still works, and `node scripts/i18n-extract.js --check` (run first by `scripts/e2e.sh`) fails until the new text has Spanish.

## How to add or change text
1. Write the English in the code as usual (text built in code: `MB.t("Delete {0} files", n)`).
2. Run `node scripts/i18n-extract.js` to list texts with no Spanish; add them to `web/i18n/es.js` (or put a translated JSON through `scripts/i18n-merge.js`). Texts that are not for people go in `scripts/i18n-ignore.json`.
3. Style: the style notes for the Spanish texts (tú, Mexican words, no anglicisms where a common word exists).

## Checks
`scripts/i18n-extract.js --check`, `tests/i18n-unit.js`, `tests/e2e/spanish.js` (every Settings page and the main pages in Spanish, a Bot's message stays untouched, the switch works), pictures: `tests/i18n-shots.js`.
