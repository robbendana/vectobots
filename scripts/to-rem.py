#!/usr/bin/env python3
"""Rewrites font sizes in px as rem (16 px = 1 rem), so one root size scales all text. Line heights and every other px stay."""
import re, sys
from fractions import Fraction
def rem(px):
    v = Fraction(px) / 16
    s = f"{float(v):.5f}".rstrip("0").rstrip(".")
    return (s[1:] if s.startswith("0.") else s) + "rem"
n = 0
def fs(m):
    global n; n += 1
    return m.group(1) + rem(m.group(2))
def font(m):
    global n
    body = m.group(2)
    # the first length in a font shorthand is the size
    new, k = re.subn(r"(?<![\w.-])(\d+(?:\.\d+)?)px", lambda x: rem(x.group(1)), body, count=1)
    n += k
    return m.group(1) + new
for p in sys.argv[1:]:
    s = open(p).read()
    t = re.sub(r"(font-size:\s*)(\d+(?:\.\d+)?)px", fs, s)
    t = re.sub(r"((?<![\w-])font:\s*)([^;}]+)", font, t)
    if t != s: open(p, "w").write(t)
print(n, "sizes rewritten")
