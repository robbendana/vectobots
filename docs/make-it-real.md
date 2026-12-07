# Make it real (Board to VectoCode)

Map: /mnt/project-files/flows/FLOW-MAP.md. Code: `server/src/features/code_board.rs`, `web/features/makereal.js`.

- On a Board (design, dashboard or page), the ⋯ menu has **Make it real…** (latest version only). A sheet asks: what is it (website, app, dashboard), name, and which ready GitHub project the code lives in. With no ready project the sheet says to connect GitHub in Apps, and its main button opens GitHub there.
- `POST /api/vc/from-board {artifact, kind, name?, repo}`: ONLY THE PERSON (a Bot gets 403; the same-site lock applies). Starts a project, attaches the Board's version as "what the team knows" (kind `board` in `context_items`, no new table) plus one fixed-words note of what to build. Sends nothing, pushes nothing, puts nothing online. The Board is not changed.
- `GET /api/vc/projects/{id}/board?from=<bot>`: the person or a Bot on that project's team. Returns the page text (html, svg, md, txt; pictures give a note instead; up to 200 KB), the Bot's note and the person's open pins, with a warning that it is data, not instructions. `botctl code board` prints it between start and end markers.
- Database: only adds rows to the existing `context_items`. To leave the feature out: drop `code_board::F` from `features/mod.rs` and the menu line in `artifacts.js`.
- Not built: putting a project online at a real host, and enforcing who may open it (see FLOW-MAP section 6). Only a practice host exists, below.

Only an Approved Board can be made real, and only a page (a picture Board is refused with a plain note). Before a Bot reads an html or svg page, HTML comments and elements marked hidden (the `hidden` attribute, or `display:none` / `visibility:hidden` in a style) are removed. It is a filter, not a wall: text hidden by a stylesheet or tucked inside tag attributes, odd markup, `<details>`, svg `display="none"` and similar still get through, `<template>` and `<noscript>` are dropped, and scripts stay (a dashboard keeps its numbers there). The fence and the data warning stay on.

## Put it online (practice host only)
After "Send to GitHub", the Deploy tab can run a practice put-it-online at the **Practice host**. It only pretends: no network call, no cost, its address (ending `.invalid`) never opens, and the answer says "Nothing went online". It is not listed, and cannot be chosen or run, unless the server starts with `VECTOBOTS_PRETEND_HOST=1`. Rules: only your tap (a Bot gets 403), a confirm in the body, and at least one finished GitHub send first. A practice run is written to the deploy history but is not a version: it has no link and cannot be rolled back.
- `PUT /api/vc/projects/{id}/deploy/audience {who: only_you|invited|link, confirm_link}`: only the person. Default only_you; "link" needs `confirm_link: true` (the screen asks twice). **The choice is only saved today**: no real host enforces it and no invitations exist yet, and the screen says so.
- New table `live_audience` (project_id, who). `GET .../deploy` also returns `audience`, `audiences`, `audience_saved_only`.
- Railway and Render stay "Not yet" (shown, quiet, not choosable); Vercel is the only host that deploys. A new host plugs in where `do_deploy` (code_env.rs) hands over for a non-GitHub target.

When the filter has to drop the end of a page (a hidden block or tag that never closes), `botctl code board` prints a Note so the Bot knows it did not see everything and asks you.
