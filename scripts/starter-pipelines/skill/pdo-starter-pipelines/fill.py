#!/usr/bin/env python3
"""Fill the blanks of the starter pipeline templates.

A template is a PDO portable pipeline document whose prompts and notes carry
blanks written `{{name}}`. This script replaces them with the values of a JSON
file, so the substitution is exact and checkable: the agent decides the
values, the script writes them.

    fill.py --list TEMPLATE...                    the blanks each template uses
    fill.py --values values.json --out DIR TEMPLATE...

A value may span several lines: its continuation lines take the indentation
of the line that holds the blank, so a value inside a YAML block scalar stays
inside it. The script refuses (exit 1) when a template uses a blank the values
file does not define, and when a `{{` is left in the output. Standard library
only.
"""

import argparse
import json
import re
import sys
from pathlib import Path

BLANK = re.compile(r"\{\{([a-z_]+)\}\}")


def blanks_of(text):
    return sorted(set(BLANK.findall(text)))


def fill(text, values):
    out = []
    for line in text.splitlines(keepends=True):
        indent = re.match(r"[ \t]*", line).group(0)

        def replace(match):
            value = str(values[match.group(1)]).strip("\n")
            return value.replace("\n", "\n" + indent)

        out.append(BLANK.sub(replace, line))
    return "".join(out)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("templates", nargs="+", type=Path)
    parser.add_argument("--list", action="store_true", help="print the blanks of each template")
    parser.add_argument("--values", type=Path, help="JSON object: blank name -> value")
    parser.add_argument("--out", type=Path, help="directory for the filled documents")
    args = parser.parse_args()

    if args.list:
        for template in args.templates:
            print(f"{template.name}: {', '.join(blanks_of(template.read_text()))}")
        return 0
    if not args.values or not args.out:
        parser.error("--values and --out are required unless --list is given")

    values = json.loads(args.values.read_text())
    args.out.mkdir(parents=True, exist_ok=True)
    used = set()
    failed = False
    for template in args.templates:
        text = template.read_text()
        needed = blanks_of(text)
        missing = [name for name in needed if name not in values]
        if missing:
            print(f"{template.name}: no value for {', '.join(missing)}", file=sys.stderr)
            failed = True
            continue
        used.update(needed)
        filled = fill(text, values)
        if "{{" in filled:
            print(f"{template.name}: a `{{{{` is left after filling", file=sys.stderr)
            failed = True
            continue
        target = args.out / template.name
        target.write_text(filled)
        print(f"{template.name} -> {target}")
    unused = sorted(set(values) - used)
    if unused:
        print(f"unused values: {', '.join(unused)}", file=sys.stderr)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
