#!/usr/bin/env python3
"""AI Build System doctor: check, heal and measure a project.

Usage:
  python doctor.py <project>            check docs and state (exit 1 on any FAIL); every problem has a 'fix:' hint
  python doctor.py <project> --heal     apply SAFE bookkeeping fixes only, then check again
  python doctor.py <project> --metrics  print the scorecard used by the retro playbook
Checks bookkeeping, not the truth of approvals or scan results. Standard library only.
"""
from __future__ import annotations

import json
import os
import re
import subprocess
import sys
from pathlib import Path

STAGES = ["1-define", "2-design", "3-build", "4-launch", "launched"]
REQUIRED_KEYS = ["project", "mode", "tier", "autonomy", "track", "stage", "next"]
BUILD_DOCS = ["brief.md", "spec.md", "decisions.md", "design.md", "distribution.md", "plan.md"]
DOCS_BY_STAGE = {"2-design": BUILD_DOCS[:3], "3-build": BUILD_DOCS, "4-launch": BUILD_DOCS, "launched": BUILD_DOCS}
PLACEHOLDER = re.compile(r"<[^<>\n]{1,80}>")
FORMAT_TOKENS = {"<id>", "<summary>", "<n>", "<k>", "<real result>", "<result>", "<role>", "<n-1>", "<name>", "<value>", "<point>", "<date>"}
CARD = re.compile(r"^- \[[ xX]\] \*\*(R\d+\.[A-Za-z0-9]+)\b", re.M)
STATUS_TASK = re.compile(r"^- \[([ xX])\] (R\d+\.[A-Za-z0-9]+)\b", re.M)
ACCEPTED = re.compile(r"^- \[[xX]\] (R\d+) accepted", re.M)
LOG_KEEP = 30

results: list[tuple[str, str, str]] = []


def report(level: str, msg: str, fix: str = "") -> None:
    results.append((level, msg, fix))


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8") if path.exists() else ""


def placeholders(text: str) -> list[str]:
    body = re.sub(r"```.*?```", "", text, flags=re.S)
    body = "\n".join(line for line in body.splitlines() if not line.lstrip().startswith(">"))
    return [p for p in PLACEHOLDER.findall(body)
            if p not in FORMAT_TOKENS and not p.startswith(("<http", "<!--", "<br", "<img", "<a "))]


def front_matter(text: str) -> dict[str, str]:
    match = re.match(r"---\n(.*?)\n---", text.lstrip("\ufeff").replace("\r\n", "\n"), flags=re.S)
    if not match:
        return {}
    pairs = (line.split(":", 1) for line in match.group(1).splitlines() if ":" in line)
    return {key.strip(): value.strip() for key, value in pairs}


def section(text: str, title: str) -> str:
    match = re.search(rf"^## {re.escape(title)}\b.*?$(.*?)(?=^## |\Z)", text, flags=re.M | re.S)
    return match.group(1) if match else ""


# ---------- checks ----------

def check_status(docs: Path) -> dict[str, str]:
    text = read(docs / "STATUS.md")
    if not text:
        report("FAIL", "docs/STATUS.md missing", "start at stages/1-define.md step 1")
        return {}
    meta = front_matter(text)
    if not meta:
        report("FAIL", "STATUS.md has no --- header", "copy the header block from templates/STATUS.md")
        return {}
    for key in REQUIRED_KEYS:
        if not meta.get(key):
            report("FAIL", f"STATUS header missing '{key}'", f"add '{key}: …' to the header (see templates/STATUS.md)")
    checks = [("tier", {"strict", "standard", "expert"}), ("autonomy", {"1", "2", "3"}),
              ("stage", set(STAGES)), ("mode", {"A", "B", "C"}),
              ("track", {"personal", "private-group", "public-free", "public-paid"})]
    for key, allowed in checks:
        if meta.get(key) and meta[key] not in allowed:
            report("FAIL", f"STATUS {key} '{meta[key]}' is invalid", f"use one of: {', '.join(sorted(allowed))}")
    if meta.get("decider", "self") not in {"self", "jev"}:
        report("FAIL", "STATUS decider must be self or jev", "set 'decider: self' unless the Jev adapter is set up")
    if meta.get("stage", "1-define") != "1-define":
        unfilled = [k for k, v in meta.items() if PLACEHOLDER.search(v)]
        if unfilled:
            report("FAIL", f"STATUS header has placeholders: {', '.join(unfilled)}", "fill them with real values")
    entries = section(text, "Log").count("\n- ")
    if entries > LOG_KEEP + 10:
        report("WARN", f"STATUS log has {entries} entries", "run doctor --heal to archive old lines")
    if "## Friction" not in text:
        report("WARN", "STATUS has no '## Friction' section", "run doctor --heal to add it")
    return meta


def check_docs(docs: Path, stage: str) -> None:
    for name in DOCS_BY_STAGE.get(stage, []):
        text = read(docs / name)
        if not text:
            report("FAIL", f"docs/{name} missing for stage {stage}", f"create it from templates/{name}")
        elif stage in {"3-build", "4-launch", "launched"} and placeholders(text):
            report("WARN", f"docs/{name} has unfilled <placeholders>", "fill or delete them")
    brief = read(docs / "brief.md")
    if brief and stage != "1-define":
        for heading in ("### In", "### Out"):
            if heading not in brief:
                report("FAIL", f"brief.md has no '{heading}' section", "add the scope section from templates/brief.md")


def check_plan_and_status(docs: Path) -> None:
    plan, status = read(docs / "plan.md"), read(docs / "STATUS.md")
    ids = []
    for match in CARD.finditer(plan):
        line = plan[match.start():].splitlines()[0]
        ids.append(match.group(1))
        if "done check" not in line.lower():
            report("FAIL", f"plan.md task {match.group(1)} has no 'Done check'", "add '**Done check:** <command or result>'")
    if plan and not ids:
        level = "FAIL" if front_matter(status).get("stage") in {"3-build", "4-launch", "launched"} else "WARN"
        report(level, "plan.md has no task cards", "use the card format in templates/plan.md")
    if len(ids) != len(set(ids)):
        report("FAIL", "plan.md has duplicate task IDs", "give every task a unique ID")
    status_entries = STATUS_TASK.findall(section(status, "Tasks"))
    if len(status_entries) != len({task for _, task in status_entries}):
        report("FAIL", "STATUS has duplicate task IDs", "keep one checklist entry per task")
    missing = sorted(set(ids) - {task for _, task in status_entries})
    if missing:
        report("WARN", f"{len(missing)} plan tasks missing from STATUS ({', '.join(missing[:5])})", "run doctor --heal")
    for release in ACCEPTED.findall(section(status, "Tasks")):
        for kind in ("qa", "security", "review", "retro"):
            if not (docs / "reports" / f"{release}-{kind}.md").exists():
                level = "WARN" if kind == "retro" else "FAIL"
                playbook = {"qa": "qa", "security": "security-review", "review": "code-review", "retro": "retro"}[kind]
                report(level, f"{release} accepted but reports/{release}-{kind}.md missing",
                       f"run playbooks/{playbook}.md for {release}")


def check_lifecycle(docs: Path, meta: dict[str, str]) -> None:
    status, plan = read(docs / "STATUS.md"), read(docs / "plan.md")
    stage = meta.get("stage", "1-define")
    gates = set(re.findall(r"^- \[[xX]\] (G[124])\b", section(status, "Gates"), flags=re.M))
    required = {"2-design": {"G1"}, "3-build": {"G1", "G2"},
                "4-launch": {"G1", "G2"}, "launched": {"G1", "G2", "G4"}}.get(stage, set())
    if meta.get("autonomy") == "3":
        required = required - {"G1"}
    for gate in sorted(required - gates):
        report("FAIL", f"stage {stage} lacks recorded {gate} approval", "confirm actual owner approval; never tick a gate to silence the doctor")
    plan_tasks = {m.group(1): plan[m.start():].splitlines()[0].startswith(("- [x]", "- [X]")) for m in CARD.finditer(plan)}
    status_tasks = {task: mark.lower() == "x" for mark, task in STATUS_TASK.findall(section(status, "Tasks"))}
    next_task = re.match(r"^(R\d+\.[A-Za-z0-9]+)\b", meta.get("next", ""))
    if next_task and next_task.group(1) not in plan_tasks:
        report("FAIL", "STATUS next refers to an unknown task", "set next to an existing card or a specific stage step")
    for task in plan_tasks.keys() & status_tasks.keys():
        if plan_tasks[task] != status_tasks[task]:
            report("FAIL", f"completion disagrees for {task}", "reconcile plan and STATUS against actual work and gate evidence")
    accepted = set(ACCEPTED.findall(section(status, "Tasks")))
    for task, complete in plan_tasks.items():
        release = task.split(".")[0]
        if (release in accepted or stage in {"4-launch", "launched"}) and (not complete or not status_tasks.get(task)):
            report("FAIL", f"accepted or launch-stage task {task} is incomplete", "finish its gate or correct the release state")
    if stage in {"4-launch", "launched"}:
        releases = {task.split(".")[0] for task in plan_tasks if not task.startswith("R0.")}
        if not releases or releases - accepted:
            report("FAIL", "launch stage lacks accepted releases", "record actual G3 acceptance for every planned release")


def is_secret_env(name: str) -> bool:
    filename = Path(name).name.lower()
    return (filename == ".env" or filename.startswith(".env.")) and filename != ".env.example"


def check_env_files(root: Path) -> None:
    try:
        tracked = subprocess.run(["git", "ls-files", "-z"], cwd=root, capture_output=True, text=True, timeout=20)
        if tracked.returncode:
            report("FAIL", "Git inventory unavailable", "initialize project Git at R0 or resolve Git access; secret-file check was not run")
            return
        leaked = [name for name in tracked.stdout.split("\0") if name and is_secret_env(name)]
        if leaked:
            report("FAIL", "secret environment files tracked: " + ", ".join(leaked),
                   "HARD STOP: tell the owner; rotate exposed credentials and agree how to remove tracked secrets")
        probes = {".env", ".env.local", ".env.production", ".env.staging", "subdir/.env.local"}
        skip = {".git", "node_modules", ".venv", "venv", "legacy", "dist", "build"}
        for folder, dirs, names in os.walk(root):
            dirs[:] = [name for name in dirs if name not in skip]
            probes.update((Path(folder) / name).relative_to(root).as_posix() for name in names if is_secret_env(name))
        for name in sorted(probes):
            ignored = subprocess.run(["git", "check-ignore", "--no-index", "-q", "--", name], cwd=root,
                                     capture_output=True, text=True, timeout=20)
            if ignored.returncode == 1:
                report("FAIL", f"environment path is not ignored: {name}", "add effective .env* exclusions; keep only .env.example as a safe sample")
            elif ignored.returncode != 0:
                report("FAIL", "Git ignore check failed", "resolve Git access; ignore protection could not be verified")
                return
    except (OSError, subprocess.SubprocessError):
        report("FAIL", "Git environment-file checks unavailable", "install or repair Git; do not claim secrets are excluded")


def check_build(root: Path, stage: str) -> None:
    if stage not in {"3-build", "4-launch", "launched"}:
        return
    agents = read(root / "AGENTS.md")
    if not agents:
        report("WARN", "AGENTS.md missing", "create it from templates/AGENTS.md (R0)")
    elif placeholders(agents):
        report("WARN", "AGENTS.md has unfilled <placeholders>", "fill them (R0)")
    check_env_files(root)


# ---------- heal (safe, mechanical only) ----------

def heal(root: Path) -> list[str]:
    docs, done = root / "docs", []
    status_path = docs / "STATUS.md"
    text = read(status_path)
    if not text:
        return done
    if not (docs / "reports").exists():
        (docs / "reports").mkdir(parents=True)
        done.append("created docs/reports/")
    if "## Friction" not in text:
        friction = "## Friction\nOne line each time a system instruction was unclear, missing or contradictory.\n-\n\n"
        text = text.replace("## Log", friction + "## Log", 1) if "## Log" in text else text + "\n" + friction
        done.append("added '## Friction' section to STATUS")
    plan_ids = [m.group(1) for m in CARD.finditer(read(docs / "plan.md"))]
    have = {task for _, task in STATUS_TASK.findall(section(text, "Tasks"))}
    missing = [i for i in plan_ids if i not in have]
    if missing:
        block = "\n### Added by doctor --heal (check order)\n" + "".join(f"- [ ] {i}\n" for i in missing)
        match = re.search(r"^## Tasks\b.*?$(.*?)(?=^## |\Z)", text, flags=re.M | re.S)
        if match:
            text = text[:match.end(1)] + block + "\n" + text[match.end(1):]
        else:
            text += "\n## Tasks\n" + block
        done.append(f"added {len(missing)} missing task IDs to STATUS")
    lines = [line for line in section(text, "Log").splitlines() if line.startswith("- ") and line.strip() != "-"]
    if len(lines) > LOG_KEEP:
        old = lines[LOG_KEEP:]
        archive = docs / "reports" / "log-archive.md"
        archive.write_text(read(archive) + "\n".join(old) + "\n", encoding="utf-8")
        body = section(text, "Log")
        kept, count = [], 0
        for line in body.splitlines(keepends=True):
            if line.startswith("- ") and line.strip() != "-":
                count += 1
                if count > LOG_KEEP:
                    continue
            kept.append(line)
        match = re.search(r"^## Log\b.*?$(.*?)(?=^## |\Z)", text, flags=re.M | re.S)
        if match:
            text = text[:match.start(1)] + "".join(kept) + text[match.end(1):]
        done.append(f"archived {len(old)} old log lines to docs/reports/log-archive.md")
    if done:
        status_path.write_text(text, encoding="utf-8")
    return done


# ---------- metrics ----------

def reject_constant(value: str) -> None:
    raise ValueError("nonfinite number")


def decision_records(path: Path) -> tuple[list[dict], list[int]]:
    records, invalid = [], []
    for number, line in enumerate(read(path).splitlines(), 1):
        if not line.strip():
            continue
        try:
            entry = json.loads(line, parse_constant=reject_constant)
            if not isinstance(entry, dict):
                raise ValueError("record must be an object")
            records.append(entry)
        except (ValueError, TypeError):
            invalid.append(number)
    return records, invalid


def task_events(text: str) -> dict:
    """Rates count passing events, not tasks; legacy literal formats are explicit."""
    counts = dict(task_log_events=0, legacy_task_log_events=0, excluded_task_id_events=0,
                  invalid_task_gate_events=0, invalid_task_attempt_events=0,
                  failed_task_gate_events=0, pending_task_gate_events=0)
    attempts = []
    for line in text.splitlines():
        fields = [part.strip() for part in line.strip().removeprefix("- ").split("·")]
        dated = len(fields) >= 3 and re.fullmatch(r"\d{4}-\d{2}-\d{2}", fields[0])
        legacy = (len(fields) >= 3 and fields[0] == "date" and fields[2] == "task")
        undated = len(fields) >= 2 and (fields[1] == "task" or fields[1].startswith("check:"))
        if not (dated or legacy or undated):
            continue
        task = fields[1] if dated or legacy else fields[0]
        if not task.startswith("R"):
            continue
        if not re.fullmatch(r"R\d+\.[A-Za-z0-9]+", task):
            counts["excluded_task_id_events"] += 1
            continue
        counts["task_log_events"] += 1
        counts["legacy_task_log_events"] += int(not dated)
        gates = [part[5:].strip() for part in fields if part.startswith("gate:")]
        values = [part[9:].strip() for part in fields if part.startswith("attempts:")]
        gate = gates[0] if len(gates) == 1 else None
        valid_attempt = len(values) == 1 and re.fullmatch(r"[1-9]\d*", values[0])
        try:
            number = int(values[0]) if valid_attempt else None
        except ValueError:
            number = None
        if number is None:
            counts["invalid_task_attempt_events"] += 1
        if gate not in {"pass", "fail", "pending"}:
            counts["invalid_task_gate_events"] += 1
        elif gate == "fail":
            counts["failed_task_gate_events"] += 1
        elif gate == "pending":
            counts["pending_task_gate_events"] += 1
        elif number is not None:
            attempts.append(number)
    counts["passing_task_gate_events_with_attempts"] = len(attempts)
    counts["task_log_entries_missing_pass_attempts"] = counts["invalid_task_attempt_events"]
    counts["gate_first_pass_rate"] = round(attempts.count(1) / len(attempts), 2) if attempts else None
    counts["avg_attempts"] = round(sum(attempts) / len(attempts), 2) if attempts else None
    return counts


def metrics(root: Path) -> dict:
    docs = root / "docs"
    status = read(docs / "STATUS.md")
    log_text = section(status, "Log") + "\n" + read(docs / "reports" / "log-archive.md")
    tasks = STATUS_TASK.findall(section(status, "Tasks"))
    events = task_events(log_text)
    blocked = [l for l in section(status, "Blocked").splitlines() if l.startswith("- ") and "none" not in l.lower()]
    friction = [l for l in section(status, "Friction").splitlines() if l.startswith("- ") and l.strip() != "-"]
    decisions, invalid = decision_records(docs / "reports" / "decisions.jsonl")
    escalated = [d for d in decisions if str(d.get("action", "")).startswith(("ask", "severity_raised", "treat_as"))]
    return {
        "tasks_done": sum(1 for mark, _ in tasks if mark.lower() == "x"), "tasks_total": len(tasks),
        **events,
        "releases_accepted": len(ACCEPTED.findall(section(status, "Tasks"))),
        "budget_current_release": front_matter(status).get("budget") or None,
        "blocked_open": len(blocked), "friction_notes": len(friction),
        "tier_downgrades": len(re.findall(r"downgrade", log_text, flags=re.I)),
        "decisions_logged": len(decisions), "decisions_escalated": len(escalated),
        "decisions_by_jev": sum(1 for d in decisions if d.get("decider") == "jev"),
        "invalid_decision_lines": invalid,
    }


def main() -> int:
    results.clear()
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    root = Path(args[0] if args else ".").resolve()
    if "--metrics" in sys.argv:
        print(json.dumps(metrics(root), indent=2))
        return 0
    if "--heal" in sys.argv:
        changes = heal(root)
        print("Healed: " + ("; ".join(changes) if changes else "nothing needed"))
    meta = check_status(root / "docs")
    stage = meta.get("stage", "1-define")
    check_docs(root / "docs", stage)
    check_plan_and_status(root / "docs")
    check_lifecycle(root / "docs", meta)
    check_build(root, stage)
    if not any(level == "FAIL" for level, _, _ in results):
        report("PASS", f"stage {stage}, next: {meta.get('next', '?')}")
    for level, msg, fix in results:
        print(f"{level:4}  {msg}" + (f"\n      fix: {fix}" if fix else ""))
    fails = sum(1 for r in results if r[0] == "FAIL")
    print(f"\nDoctor: {fails} FAIL, {sum(1 for r in results if r[0] == 'WARN')} WARN ({root.name})")
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
