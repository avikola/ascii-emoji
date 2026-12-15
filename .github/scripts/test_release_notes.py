import json
import tomllib
import unittest
from pathlib import Path

from release_notes import release_notes


class ReleaseNotesTests(unittest.TestCase):
    def test_repository_version_has_release_notes(self):
        root = Path(__file__).resolve().parents[2]
        version = json.loads((root / ".github/.release-please-manifest.json").read_text(encoding="utf-8"))["."]
        cargo = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))
        changes = (root / "CHANGELOG.md").read_text(encoding="utf-8")
        self.assertTrue(release_notes(f"v{version}", cargo["package"]["version"], changes))

    def test_readme_downloads_match_the_release(self):
        root = Path(__file__).resolve().parents[2]
        version = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
        downloads = (root / "README.md").read_text(encoding="utf-8").split("### Download and run")[1].split("### Install with Cargo")[0]
        releases = "https://github.com/avikola/ascii-emoji/releases"
        self.assertIn(f"[v{version}]({releases}/tag/v{version})", downloads)
        for archive in ("x86_64-pc-windows-msvc.zip", "aarch64-apple-darwin.tar.gz", "x86_64-unknown-linux-gnu.tar.gz"):
            self.assertIn(f"]({releases}/download/v{version}/ascii-emoji-v{version}-{archive})", downloads)

    def test_only_the_tagged_section_is_included(self):
        changes = """# Changelog
## Unreleased
- Later work

## [0.2.0] - 2026-06-10

### Added
- Rotate 🔥

### Fixed
- Resize

## [0.1.0] - 2026-04-10
- First release
"""
        self.assertEqual(
            release_notes("v0.2.0", "0.2.0", changes),
            "### Added\n- Rotate 🔥\n\n### Fixed\n- Resize",
        )
        self.assertEqual(release_notes("v0.1.0", "0.1.0", changes), "- First release")

    def test_release_please_heading(self):
        entry = "## [0.1.1](https://github.com/avikola/ascii-emoji/compare/v0.1.0...v0.1.1) (2026-12-15)\n\n### Bug Fixes\n\n* Fix timing\n"
        self.assertEqual(release_notes("v0.1.1", "0.1.1", entry), "### Bug Fixes\n\n* Fix timing")
        for invalid in [entry + entry, entry.replace("15)", "15"), entry.replace("12-15", "02-30")]:
            with self.assertRaises(ValueError):
                release_notes("v0.1.1", "0.1.1", invalid)

    def test_invalid_inputs_stop_publication(self):
        entry = "## [0.1.0] - 2026-04-10\n- First release\n"
        for tag, version, changes in [
            ("v0.2.0", "0.1.0", entry),
            ("v0.1.0-rc.1", "0.1.0-rc.1", entry.replace("0.1.0", "0.1.0-rc.1")),
            ("v0.1.0", "0.1.0", "## Unreleased\n- First release"),
            ("v0.1.0", "0.1.0", entry + entry),
            ("v0.1.0", "0.1.0", entry.splitlines()[0]),
            ("v0.1.0", "0.1.0", entry.replace("04-10", "02-30")),
        ]:
            with self.subTest(tag=tag, changes=changes), self.assertRaises(ValueError):
                release_notes(tag, version, changes)
