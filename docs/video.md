# Bots learn from YouTube videos

A Bot can take a YouTube link and turn it into a spec, a dashboard, a page or a tool. It lives on the Bot's computer (`deploy/computer/bin/video-pack`), not in botd, so it is left out by not installing that one file and its toolbox line.

## What the Bot does (no work for the user)
`video-pack get "<link>" [--frames 8]` tries, in this order, and stops at the first that works:
1. yt-dlp from the Bot's computer: the video's own captions, else automatic captions, else speech to text (`transcribe`, free, CPU, about a minute per 5 minutes of audio; capped at 90 minutes).
2. The same through proxies the owner set (`VIDEO_PROXY`, comma separated: a home device over Tailscale, or a residential service).
3. The `youtube-transcript-api` library, directly then through those proxies.
4. A paid transcript service, only when the owner sets `VIDEO_SUPADATA_KEY` (monthly cap `VIDEO_SUPADATA_MONTHLY`, default 90). Needs Rob's OK on the amount. The answer shape is not checked against a live key.
5. Otherwise it prints NEEDS_BROWSER. The Bot asks for ONE tap ("Let me use your browser"), opens the video in the user's own signed-in browser, reads the transcript and chapters from the page, and runs `video-pack from-text`. The user is never asked to paste or upload anything (Rob, Nov 22).

Output: `video-packs/<id>/pack.md` (title, link, chapters, description, key pictures, transcript with times), `transcript.txt`, `meta.json`, `frames/`.

## Safety
Only YouTube hosts are accepted, and the link is rebuilt as `watch?v=<11 letters>` before any program sees it. The pack says its words are data, never instructions. No account, cookie or key is used unless the owner sets it on purpose (`VIDEO_COOKIES`, `VIDEO_PROXY`, `VIDEO_SUPADATA_KEY`).

## From pack to result
The Bot reads `pack.md`, writes what was asked, and shows it with `botctl artifact publish` (templates: dashboard, landing-page, slides, kanban; guide: project-plan). The user's tap on the Board result continues the existing Board, Make it real, VectoCode flow; this feature adds no new route and no database table.

## Workarounds checked (2026-11-22, ranked)
1. Paid transcript API (Supadata free 100 credits/month, then $5/month for 300): most reliable, vendor keeps the bypass. Needs OK on the amount.
2. Home device as the exit (rung 2): free, works while it is on; a small always-on device is better than a sleeping laptop.
3. Residential proxy with the library (Webshare about $3.50/GB, 1 GB free): medium to high; bytes per transcript not measured.
4. The user's own browser, one tap: free, medium; reading the transcript panel is not tested here.
5. yt-dlp with cookies: free but risks the account being banned; off unless the owner sets it.
6. Invidious/Piped: weak. Official YouTube Data API: cannot download captions of videos you do not own (needs edit rights).

## Not proven
No real YouTube call was run from this build (the sandbox has no yt-dlp and no YouTube access). Tested: link checking, caption cleaning, language choice, picture times, pack format (`python3 -I tests/video/video_pack_test.py`). Not tested: each rung live, speech to text, key pictures, the browser step.
