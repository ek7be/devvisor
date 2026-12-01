#!/usr/bin/env python3
"""Rewrite the Homebrew cask's version to the version being released.

Usage: python3 scripts/bump_cask.py 0.2.0
"""
from __future__ import annotations

import re
import sys
from pathlib import Path

CASK = Path(__file__).resolve().parent.parent / "Casks" / "devvisor.rb"


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__.strip(), file=sys.stderr)
        return 2
    version = sys.argv[1].lstrip("v")
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        print(f"error: invalid version {version!r}", file=sys.stderr)
        return 2

    text = CASK.read_text(encoding="utf-8")
    updated, count = re.subn(r'(?m)^  version "[^"]+"$', f'  version "{version}"', text, count=1)
    if count != 1:
        print(f"error: no version line found in {CASK}", file=sys.stderr)
        return 1
    if updated == text:
        print(f"cask already at {version}")
        return 0
    CASK.write_text(updated, encoding="utf-8")
    print(f"cask bumped to {version}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
