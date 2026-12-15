"""Extract the dated changelog entry for a stable CLI release (Python 3.11+)."""

import re
import sys
import tomllib
from datetime import date
from pathlib import Path


def release_notes(tag, version, changelog):
    if tag != f"v{version}" or not re.fullmatch(r"v(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2}", tag):
        raise ValueError(f"expected a stable vX.Y.Z tag matching Cargo.toml ({version})")

    sections = re.split(r"^##[ \t]+", changelog, flags=re.MULTILINE)
    prefix = rf"\[{re.escape(version)}\]"
    legacy = rf"{prefix} - (\d{{4}}-\d{{2}}-\d{{2}})"
    generated = rf"{prefix}\(https://[^ )]+\) \((\d{{4}}-\d{{2}}-\d{{2}})\)"
    matches = []
    for section in sections[1:]:
        heading, _, body = section.partition("\n")
        match = re.fullmatch(legacy, heading.strip()) or re.fullmatch(generated, heading.strip())
        if match:
            date.fromisoformat(match[1])
            matches.append(body.strip())
    if len(matches) != 1 or not matches[0]:
        raise ValueError(f"expected one nonempty dated entry for [{version}]")
    return matches[0]


if __name__ == "__main__":
    manifest = tomllib.loads(Path("Cargo.toml").read_text(encoding="utf-8"))
    changes = Path("CHANGELOG.md").read_text(encoding="utf-8")
    sys.stdout.reconfigure(encoding="utf-8")
    print(release_notes(sys.argv[1], manifest["package"]["version"], changes))
