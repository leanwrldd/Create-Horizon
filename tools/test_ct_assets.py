"""Checks the connected-texture sheet import: `python -m unittest tools/test_ct_assets.py` from the repository root."""

import re
import sys
import tempfile
import unittest
from io import BytesIO
from pathlib import Path
from zipfile import ZipFile

sys.path.insert(0, str(Path(__file__).parent))

import ct_assets

RULES = Path(__file__).resolve().parent.parent / "mod/src/kinetics/src/rules/connected_textures.rs"


class CtSheets(unittest.TestCase):
    def test_the_rules_and_the_import_list_the_same_sheets(self):
        text = RULES.read_text(encoding="utf-8")
        listed = re.search(r"pub const SHEETS: \[&str; (\d+)\] = \[(.*?)\];", text, re.S)
        self.assertIsNotNone(listed, "no SHEETS in connected_textures.rs")
        sheets = re.findall(r'"([a-z0-9_:/]+)"', listed.group(2))
        self.assertEqual(len(sheets), int(listed.group(1)))
        self.assertEqual(set(sheets), set(ct_assets.SHEETS))

    def test_the_sheets_are_copied_from_the_jar(self):
        raw = BytesIO()
        with ZipFile(raw, "w") as jar:
            for sprite in ct_assets.SHEETS:
                jar.writestr(ct_assets.texture_path(sprite), sprite.encode())
        with ZipFile(BytesIO(raw.getvalue())) as jar, tempfile.TemporaryDirectory() as dest:
            self.assertEqual(ct_assets.import_ct(jar, Path(dest)), list(ct_assets.SHEETS))
            path = Path(dest) / "assets/create/textures/block/vault/vault_top_large.png"
            self.assertEqual(path.read_bytes(), b"create:block/vault/vault_top_large")

    def test_a_jar_without_a_sheet_is_refused(self):
        raw = BytesIO()
        with ZipFile(raw, "w") as jar:
            jar.writestr("other.txt", b"")
        with ZipFile(BytesIO(raw.getvalue())) as jar, tempfile.TemporaryDirectory() as dest:
            with self.assertRaises(KeyError):
                ct_assets.import_ct(jar, Path(dest))


if __name__ == "__main__":
    unittest.main()
