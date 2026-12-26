"""Prove the checked-in catalogues retain upstream's translations, with the app's own name, and have the window's own."""
import json
from pathlib import Path
import unittest
import xml.etree.ElementTree as ET

from convert_resources import LEFT_OUT, OWN, SOURCE, renamed

CRATE = Path(__file__).resolve().parents[1]

class ResourceParity(unittest.TestCase):
    # L10N-01: compare every retained key and value, in all 47 cultures.
    def test_every_upstream_translation_is_unchanged(self):
        for file in SOURCE.glob("*/*.resw"):
            with self.subTest(culture=file.parent.name):
                nodes = ET.parse(file).getroot().findall("data")
                expected = {n.attrib["name"]: renamed(n.attrib["name"], n.findtext("value", "")) for n in nodes if n.attrib["name"] not in LEFT_OUT}
                expected |= OWN[file.parent.name]
                actual = json.loads((CRATE / "resources" / (file.parent.name + ".json")).read_text(encoding="utf-8"))
                self.assertEqual(actual, expected)

    def test_own_texts_exist_in_every_language(self):
        keys = set(OWN["en-US"])
        for culture, texts in OWN.items():
            self.assertEqual(set(texts), keys, culture)
            self.assertTrue(all(text.strip() for text in texts.values()), culture)

    def test_exact_language_coverage(self):
        upstream = {p.parent.name for p in SOURCE.glob("*/*.resw")}
        converted = {p.stem for p in (CRATE / "resources").glob("*.json")}
        self.assertEqual(len(upstream), 47)
        self.assertEqual(converted, upstream)

    def test_no_duplicate_upstream_resource_keys(self):
        for file in SOURCE.glob("*/*.resw"):
            keys = [n.attrib["name"] for n in ET.parse(file).getroot().findall("data")]
            self.assertEqual(len(keys), len(set(keys)), str(file))

if __name__ == "__main__":
    unittest.main()
