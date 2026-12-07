# 0011: The address service (checkpoint/) is JavaScript on Cloudflare Workers

Date: 2026-11-22. Status: accepted.

The address service in `checkpoint/` is written in JavaScript for Cloudflare Workers, as a named exception to the Rust-first rule, because it is a separate small service and not part of botd: it hands out server names and sends reset emails, runs on Cloudflare and shares no code with the app. Nobody puts it online without Rob's OK, and it needs Rob's Cloudflare account.
