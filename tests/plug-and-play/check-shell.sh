#!/usr/bin/env bash
# bash -n and shellcheck on every script of the plug-and-play setup. Run: tests/plug-and-play/check-shell.sh
set -uo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.." || exit 1
command -v shellcheck >/dev/null || pip install -q shellcheck-py >/dev/null 2>&1
bad=0
for f in deploy/install.sh deploy/private-mode.sh tests/plug-and-play/install-chroot.sh tests/plug-and-play/inner-install.sh tests/plug-and-play/check-shell.sh; do
  if bash -n "$f" && shellcheck "$f"; then echo "ok   - $f (bash -n, shellcheck $(shellcheck --version | sed -n 's/^version: //p'))"; else echo "FAIL - $f"; bad=1; fi
done
exit $bad
