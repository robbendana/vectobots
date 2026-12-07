#!/usr/bin/env python3
"""AI Build System decision adapter: typed decisions with a fixed policy, and Jev as an optional decider.

Usage (run from the project folder; standard library only unless Jev is used):
  python tools/decide.py list                                   # show decision points
  python tools/decide.py ask <point> --state "<short situation>"  # Jev decides if configured, else prints the question
  python tools/decide.py log <point> --state "..." --answer <label|score|prob> --confidence <0-1>
                                                                # record the building AI's own answer ('self') and get the action
  python tools/decide.py probe                                  # verify a valid Jev response without printing it

Jev (optional): pip install typesafe-sdk, set OPENROUTER_API_KEY (via OpenRouter) or TYPESAFE_API_KEY (direct) in your user environment (never in the repo),
and set 'decider: jev' in docs/STATUS.md. Without these, everything works with decider 'self'.
Decisions are appended to docs/reports/decisions.jsonl for the retro and improvement loops.
Decisions can route, classify and escalate. They can never skip a gate or loosen a hard stop.
"""
from __future__ import annotations

import argparse
import json
import math
import os
import re
import sys
from datetime import datetime, timezone
from pathlib import Path

HERE = Path(__file__).resolve().parent
POINTS_FILE = HERE / "decision_points.json"
LOG_FILE = Path("docs/reports/decisions.jsonl")
STATE_LIMIT = 4000  # characters; keep decisions small and cheap


def load_points() -> dict:
    return json.loads(POINTS_FILE.read_text(encoding="utf-8"))["points"]


def project_settings() -> dict[str, str]:
    status = Path("docs/STATUS.md")
    if status.exists():
        match = re.match(r"---\n(.*?)\n---", status.read_text(encoding="utf-8-sig"), flags=re.S)
        if match:
            pairs = (line.split(":", 1) for line in match.group(1).splitlines() if ":" in line)
            return {key.strip(): value.strip() for key, value in pairs}
    return {}


def decider_setting() -> str:
    return project_settings().get("decider", "self")


def bounded_number(value, low: float, high: float) -> float:
    if isinstance(value, bool):
        raise ValueError("boolean is not a numeric answer")
    number = float(value)
    if not math.isfinite(number) or not low <= number <= high:
        raise ValueError("numeric answer is outside its allowed range")
    return number


def validate_answer(point: dict, answer, confidence, probabilities) -> None:
    kind = point["type"]
    if kind == "choice":
        if not isinstance(answer, str) or answer not in point["criteria"]:
            raise ValueError("unknown choice label")
    elif kind == "noul":
        bounded_number(answer, 0, 1)
    elif kind == "score":
        number = bounded_number(answer, 0, len(point["criteria"]) - 1)
        if not number.is_integer():
            raise ValueError("score must be an integer")
    else:
        raise ValueError("unknown decision type")
    if confidence is not None:
        bounded_number(confidence, 0, 1)
    if probabilities is not None:
        if kind != "choice" or not isinstance(probabilities, dict) or set(probabilities) != set(point["criteria"]):
            raise ValueError("probabilities must cover every choice label")
        total = sum(bounded_number(value, 0, 1) for value in probabilities.values())
        if not math.isclose(total, 1, abs_tol=0.01):
            raise ValueError("probabilities must sum to one")


def apply_policy(point: dict, answer, confidence: float | None) -> str:
    """Deterministic policy: the same rules whoever answered."""
    policy, kind = point.get("policy", {}), point["type"]
    try:
        validate_answer(point, answer, confidence, None)
    except (ValueError, TypeError, OverflowError):
        return "ask_owner"
    if policy.get("only_when"):
        settings = project_settings()
        if policy["only_when"] != "autonomy 3" or settings.get("autonomy") != "3" or settings.get("tier") not in {"standard", "expert"}:
            return "ask_owner"
    if "min_confidence" in policy and (confidence is None or float(confidence) < policy["min_confidence"]):
        action = policy.get("below", "ask_owner")
        return "ask_owner" if action == "choose_higher_of_top_two" else action
    if kind == "noul":
        prob = float(answer)
        return policy["yes"] if prob >= policy["yes_at_or_above"] else policy["no"]
    if kind == "score":
        return policy["then"] if int(float(answer)) >= policy["at_or_above"] else policy["else"]
    label = str(answer)
    return policy.get("on_label", {}).get(label, f"proceed:{label}")


def higher_of_top_two(point: dict, probabilities: dict) -> str:
    top_two = sorted(probabilities, key=lambda label: float(probabilities[label]), reverse=True)[:2]
    order = point.get("order", list(point["criteria"]))
    return max(top_two, key=order.index)


def log(entry: dict) -> None:
    LOG_FILE.parent.mkdir(parents=True, exist_ok=True)
    with LOG_FILE.open("a", encoding="utf-8") as handle:
        handle.write(json.dumps(entry, ensure_ascii=False, allow_nan=False) + "\n")


def jev_question(point: dict):
    import typesafe_sdk as ts  # optional dependency

    if point["type"] == "choice":
        return ts.Choice(instructions=point["instructions"], criteria=point["criteria"])
    if point["type"] == "score":
        return ts.Score(instructions=point["instructions"], criteria=point["criteria"])
    return ts.Noul(instructions=point["instructions"])


def ask_jev(name: str, point: dict, state: str):
    import typesafe_sdk as ts

    if os.environ.get("OPENROUTER_API_KEY") and not os.environ.get("TYPESAFE_API_KEY"):
        client = ts.TypeSafeClient(api_key=os.environ["OPENROUTER_API_KEY"],
                                   base_url=os.environ.get("TYPESAFE_BASE_URL", "https://openrouter.ai/api"))
    else:
        client = ts.TypeSafeClient()  # reads TYPESAFE_API_KEY (and TYPESAFE_BASE_URL if set)
    response = client.system_one(state[:STATE_LIMIT], {name: jev_question(point)})
    answers = getattr(response, "answers", None) or response["answers"]
    result = answers[name]
    get = (lambda k: getattr(result, k, None)) if not isinstance(result, dict) else result.get
    if point["type"] == "choice":
        return get("choice"), get("confidence"), get("probabilities")
    if point["type"] == "score":
        return get("score"), get("confidence"), get("probabilities")
    return get("noul"), None, None


def jev_ready() -> tuple[bool, str]:
    if not (os.environ.get("TYPESAFE_API_KEY") or os.environ.get("OPENROUTER_API_KEY")):
        return False, "no key: set OPENROUTER_API_KEY (OpenRouter) or TYPESAFE_API_KEY (TypeSafe direct)"
    try:
        import typesafe_sdk  # noqa: F401
    except ImportError:
        return False, "typesafe-sdk is not installed (pip install typesafe-sdk)"
    return True, "ok"


def finish(name: str, point: dict, state: str, decider: str, answer, confidence, probabilities) -> None:
    invalid = False
    try:
        validate_answer(point, answer, confidence, probabilities)
    except (ValueError, TypeError, OverflowError):
        answer, confidence, action, invalid = None, None, "ask_owner", True
    if not invalid:
        action = apply_policy(point, answer, confidence)
        if name == "finding_severity" and confidence is not None and float(confidence) < point["policy"]["min_confidence"] and probabilities:
            answer = max((answer, higher_of_top_two(point, probabilities)), key=point["order"].index)
            action = "severity_raised_for_safety"
    log({"time": datetime.now(timezone.utc).isoformat(timespec="seconds"), "point": name, "decider": decider,
         "answer": answer, "confidence": confidence, "action": action, "invalid_response": invalid})
    print(json.dumps({"point": name, "decider": decider, "answer": answer, "confidence": confidence, "action": action}, allow_nan=False))


def cmd_ask(args, points) -> int:
    point = points[args.point]
    ready, reason = jev_ready()
    if decider_setting() == "jev" and ready:
        try:
            answer, confidence, probabilities = ask_jev(args.point, point, args.state)
            finish(args.point, point, args.state, "jev", answer, confidence, probabilities)
            return 0
        except Exception:  # provider errors may contain secrets or submitted state
            print("JEV_ERROR: decision unavailable. Falling back to self.", file=sys.stderr)
    elif decider_setting() == "jev":
        print(f"JEV_UNAVAILABLE: {reason}. Falling back to self.", file=sys.stderr)
    print("SELF_DECIDE: answer this yourself, then run: decide.py log", args.point,
          '--state "..." --answer <value> --confidence <0-1>')
    print(json.dumps({"type": point["type"], "instructions": point["instructions"],
                      "options": point.get("criteria")}, indent=2))
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="cmd", required=True)
    sub.add_parser("list")
    sub.add_parser("probe")
    ask = sub.add_parser("ask")
    ask.add_argument("point")
    ask.add_argument("--state", required=True)
    rec = sub.add_parser("log")
    rec.add_argument("point")
    rec.add_argument("--state", required=True)
    rec.add_argument("--answer", required=True)
    rec.add_argument("--confidence", type=float)
    args = parser.parse_args()
    points = load_points()

    if args.cmd == "list":
        for name, point in points.items():
            print(f"{name:22} {point['type']:6} {point['instructions'][:90]}")
        return 0
    if args.cmd == "probe":
        ready, reason = jev_ready()
        if not ready:
            print(f"Jev not ready: {reason}. The system works without it (decider: self).")
            return 1
        try:
            answer, confidence, probabilities = ask_jev("route_intent", points["route_intent"], "Owner says: 'keep going'")
            validate_answer(points["route_intent"], answer, confidence, probabilities)
            if confidence is None:
                raise ValueError("missing confidence")
        except Exception:
            print("Jev probe failed: no valid response. Use decider: self.", file=sys.stderr)
            return 1
        print("Jev probe OK.")
        return 0
    if getattr(args, "point", None) not in points:
        print(f"Unknown decision point. Options: {', '.join(points)}", file=sys.stderr)
        return 2
    if args.cmd == "ask":
        return cmd_ask(args, points)
    point = points[args.point]
    try:
        answer = float(args.answer) if point["type"] in {"noul", "score"} else args.answer
        validate_answer(point, answer, args.confidence, None)
    except (ValueError, TypeError, OverflowError):
        print("Invalid answer or confidence. Use a listed label, bounded probability, or integer score.", file=sys.stderr)
        return 2
    finish(args.point, point, args.state, "self", answer, args.confidence, None)
    return 0


if __name__ == "__main__":
    sys.exit(main())
