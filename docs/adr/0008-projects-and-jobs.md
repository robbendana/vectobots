# 0008: Projects and Jobs, and one job status for everything

Date: 2026-11-17. Status: accepted.

## Decision

- On screen a room is a Project and a plan piece is a Job. Code, routes, the CLI and the text
  sent to Bots keep "room" and "piece", so no stored data moves.
- The job status is the only record of what a Bot is doing. Faces, Today, the left column, Costs
  and result pages read it. No other signal for "working", "stuck" or "done" is added.
- Everything a Bot makes (file, page, design, dashboard, whiteboard) is the result of one job
  and is approved under "Ready to review", which grows from the review gallery.
- It ships in three installs. A1: words, counts, the job page, "Working now", read-only routes.
  A2: lead Bot chat, stored review and stopped states, checklist, cost per job, results.
  B: direct requests become jobs, and one card for every question.
- A2 and B are built on branches stacked on the A1 branch and never merged into it.
- The contract is `docs/jobs-contract.md`. The A1 build is `docs/ui-redesign-spec.md` 0.15.
- Separate project headings for Bots and rooms (spec 0.13) are dropped: a Project is the grouping.

## Why

- The owner wants the app to work like his coding projects: a project, a lead, one job per
  task, and a state he can read at a glance.
- Several branches (faces, dashboards, whiteboard, costs) were about to track work in their own
  way. One status with one owner keeps them one app.
- Renaming only what is on screen lets the first install ship in days with no data change.
