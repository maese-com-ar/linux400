"""Keep a single browsable manual set in every checkout."""
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "dev"))
import check_documentation as docs


class WikiNavigation(unittest.TestCase):
    def setUp(self):
        self.home = docs.ROOT / "wiki/Home.md"
        self.guide = docs.ROOT / "wiki/CONSOLE.md"
        self.links = {self.home: set(), self.guide: {self.home}}

    def check_link(self, text):
        anchors = {self.guide: {"controls"}}
        return list(docs.check_links(self.home, text, anchors, self.links))

    def test_relative_link_and_cycle(self):
        self.assertEqual(self.check_link("[Console](CONSOLE.md#controls)"), [])
        self.assertEqual(list(docs.check_wiki(self.links, self.links)), [])

    def test_stale_fragment_cannot_make_a_page_reachable(self):
        self.assertTrue(self.check_link("[Console](CONSOLE.md#old)"))
        self.assertIn("unreachable", next(docs.check_wiki(self.links, self.links)))

    def test_native_wiki_links_cannot_replace_local_navigation(self):
        self.assertTrue(self.check_link("[Console](https://github.com/maese-com-ar/linux400/wiki/CONSOLE)"))
        self.assertEqual(self.links[self.home], set())

    def test_alias_collision_and_old_manuals(self):
        self.links[self.home].add(self.guide)
        self.links[docs.ROOT / "wiki/plan/console.md"] = set()
        pages = [*self.links, docs.ROOT / "docs/CONSOLE.md"]
        errors = list(docs.check_wiki(pages, self.links))
        self.assertTrue(any("unique" in error for error in errors))
        self.assertTrue(any("wiki/ only" in error for error in errors))


if __name__ == "__main__":
    unittest.main()
