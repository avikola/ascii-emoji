import unittest

from release_notes import release_notes


class ReleaseNotesTests(unittest.TestCase):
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
