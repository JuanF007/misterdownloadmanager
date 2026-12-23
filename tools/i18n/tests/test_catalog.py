"""tools/i18n/catalog.py: the real catalogs read with their flags, and translate.py keeping a
person's `#, fuzzy` row.

    python -m unittest discover -s tools/i18n/tests -v
"""

import shutil
import sys
import tempfile
import unittest
from pathlib import Path

TOOLS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(TOOLS))
from catalog import Catalog, tsv_esc, tsv_unesc  # noqa: E402

try:
    import translate
except ImportError:
    translate = None

I18N = TOOLS.parents[1] / "i18n"
NOT_CATALOGS = {"en.tsv", "languages.tsv"}


class Reading(unittest.TestCase):
    def test_every_catalog_reads_whole_and_writes_back_as_it_was(self):
        paths = [p for p in I18N.glob("*.tsv") if p.name not in NOT_CATALOGS]
        self.assertGreater(len(paths), 80)
        for path in paths:
            text = path.read_text(encoding="utf-8")
            read = Catalog(text)
            self.assertEqual(read.text(), text, path.name)
            self.assertGreater(len(read.rows), 1000, path.name)
            for key, row in read.rows.items():
                self.assertEqual([tsv_esc(key[0]), tsv_esc(key[1]), tsv_esc(row["text"])],
                                 row["cols"], path.name)

    def test_flags_belong_to_the_next_row_only(self):
        read = Catalog("#. a note\n#, machine\n\tOne\tEins\n\tTwo\tZwei\n#, fuzzy\n\tThree\tDrei\n")
        self.assertEqual([r["flag"] for r in read.rows.values()], ["machine", None, "fuzzy"])
        self.assertEqual(read.rows[("", "One")]["start"], 0)

    def test_escapes(self):
        for s in ("a\tb\nc", "C:\\new\\table", "\\n"):
            self.assertEqual(tsv_unesc(tsv_esc(s)), s)


@unittest.skipIf(translate is None, "babel (translate.py imports it) is not installed")
class Rewriting(unittest.TestCase):
    def test_rewriting_a_catalog_keeps_a_persons_fuzzy_row_and_its_flag(self):
        code, before = "ar", (I18N / "ar.tsv").read_text(encoding="utf-8")
        key, row = next((k, r) for k, r in Catalog(before).rows.items()
                        if r["flag"] is None and k[0] == "" and "{" not in k[1])
        root = translate.I18N
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            shutil.copy(I18N / "en.tsv", tmp / "en.tsv")
            lines = before.split("\n")
            lines.insert(row["line"], "#, fuzzy")
            (tmp / "ar.tsv").write_text("\n".join(lines), encoding="utf-8", newline="")
            translate.I18N = tmp
            try:
                rows = [{"context": c, "source": s, "notes": n, "plural": c == "@plural"}
                        for c, s, n in translate.source_rows()]
                have = translate.read_catalog(code)
                done, machine = {}, {}
                for i, r in enumerate(rows):
                    old = have.get((r["context"], r["source"]))
                    if old and r["context"] != "@id":
                        done[i], machine[i] = old
                self.assertFalse(have[key][1], "a #, fuzzy row is a person's, not machine")
                lang = {"code": code, "english": "Arabic", "native": "العربية"}
                translate.write_catalog(lang, rows, done, machine)
                after = Catalog((tmp / "ar.tsv").read_text(encoding="utf-8")).rows[key]
            finally:
                translate.I18N = root
        self.assertEqual((after["flag"], after["text"]), ("fuzzy", row["text"]))


if __name__ == "__main__":
    unittest.main()
