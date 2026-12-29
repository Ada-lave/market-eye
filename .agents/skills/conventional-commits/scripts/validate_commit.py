#!/usr/bin/env python3
"""Validate a commit message against Warframe Eye Conventional Commits rules."""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ALLOWED_TYPES = (
    "feat",
    "fix",
    "refactor",
    "perf",
    "style",
    "test",
    "docs",
    "build",
    "ci",
    "chore",
    "revert",
)

HEADER_RE = re.compile(
    rf"^(?P<type>{'|'.join(ALLOWED_TYPES)})"
    r"(?:\((?P<scope>[a-z0-9][a-z0-9_-]*)\))?"
    r"(?P<breaking>!)?: "
    r"(?P<subject>.+)$"
)

MAX_HEADER_LEN = 72


def validate_message(message: str) -> list[str]:
    errors: list[str] = []
    lines = message.strip().splitlines()
    if not lines:
        return ["Commit message is empty."]

    header = lines[0]
    if len(header) > MAX_HEADER_LEN:
        errors.append(
            f"Header length is {len(header)} chars (max {MAX_HEADER_LEN}): {header!r}"
        )

    match = HEADER_RE.match(header)
    if not match:
        errors.append(
            "Header must match '<type>(<scope>): <subject>' or '<type>: <subject>' "
            f"with type in {', '.join(ALLOWED_TYPES)}."
        )
        return errors

    subject = match.group("subject")
    if subject.endswith("."):
        errors.append("Subject must not end with a trailing period.")
    if subject != subject.strip():
        errors.append("Subject must not have leading or trailing whitespace.")
    if subject and subject[0].isupper() and not subject.startswith(("HTTP", "API", "OCR", "WS", "WFM", "CI", "UI", "RU", "EN", "SQLite", "Tauri", "Rust", "TypeScript", "Svelte", "Windows", "Linux", "Warframe")):
        errors.append("Subject should start with a lowercase letter (imperative mood).")

    if len(lines) > 1 and lines[1].strip() != "":
        errors.append("Second line must be blank when a commit body is present.")

    return errors


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Validate Conventional Commit message.")
    parser.add_argument("message", nargs="?", help="Commit message text to validate.")
    parser.add_argument("--file", type=Path, help="Path to a commit message file.")
    args = parser.parse_args(argv)

    if args.file:
        text = args.file.read_text(encoding="utf-8")
    elif args.message:
        text = args.message
    else:
        text = sys.stdin.read()

    errors = validate_message(text)
    if errors:
        for err in errors:
            print(f"INVALID: {err}", file=sys.stderr)
        return 1
    print("OK:", text.strip().splitlines()[0])
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
