# 0009: One trunk again. The joined build becomes the branch itself

Date: 2026-11-18. Status: accepted.

## Decision

- The stages that were built on separate branches and joined by `scripts/combined.sh` (A1, A2,
  the reload fix, A3 Boards and Library review, Huddles end with a result, B requests become
  jobs) are merged for good into one commit on the UI branch. That commit has every joined
  branch as a parent, so git knows they are merged.
- `scripts/combined.sh` and its pins, patches and tree files are removed. A build is now one
  commit: check it out and build it. It is still named by its tree hash, `git rev-parse HEAD^{tree}`.
- New work is made on top of this trunk. Another thread's branch joins it by a plain merge,
  tried first on a throwaway copy and compared file by file with that thread's own change.
- Office files as pages stay out. They need a large converter on the server and their own OK.

## Why

- The screen-by-screen remake to the approved mockup touches screens that only existed after
  the join. Painting under the join would have meant fixing every screen twice.
- The owner asked for the work to go to main on the morning of Nov 18. One trunk is what goes there.
- The pins did their job: every installed build so far was rebuilt and checked from them.
  The last pinned build is `cb9c92b3` (base `8c0e04a`).
