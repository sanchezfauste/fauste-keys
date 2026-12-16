"""Tests for scripts/site/guide.py: the translated screenshots (images) and
the translation checks (check)."""

import contextlib
import importlib.util
import io
import os
import tempfile
import unittest

SCRIPT = os.path.join(os.path.dirname(__file__), "..", "guide.py")
spec = importlib.util.spec_from_file_location("guide", SCRIPT)
guide = importlib.util.module_from_spec(spec)
spec.loader.exec_module(guide)


def write(path, text=""):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as fh:
        fh.write(text)


def read(path):
    with open(path, encoding="utf-8") as fh:
        return fh.read()


PAGE = ('<img src="../../images/guide/library.png">'
        '<img src="../../images/guide/organ.png">'
        '<img src="../../images/main-screen.png">')


class ImagesTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        root = self.tmp.name
        self.site = os.path.join(root, "site")
        self.shots = os.path.join(root, "shots")
        self.i18n = os.path.join(root, "i18n")
        os.makedirs(os.path.join(self.i18n, "es"))
        write(os.path.join(self.site, "guide", "es", "library.html"), PAGE)
        self.saved = guide.I18N
        guide.I18N = self.i18n

    def tearDown(self):
        guide.I18N = self.saved
        self.tmp.cleanup()

    def page(self):
        return read(os.path.join(self.site, "guide", "es", "library.html"))

    def test_a_translation_links_its_own_screenshots_and_keeps_english_for_the_rest(self):
        write(os.path.join(self.shots, "es", "guide", "library.png"), "png")
        with contextlib.redirect_stdout(io.StringIO()):
            guide.images(self.site, self.shots)
        self.assertTrue(os.path.isfile(os.path.join(self.site, "images", "es", "guide", "library.png")))
        self.assertEqual(
            self.page(),
            '<img src="../../images/es/guide/library.png">'
            '<img src="../../images/guide/organ.png">'
            '<img src="../../images/main-screen.png">',
        )

    def test_a_translation_links_its_own_main_screen(self):
        write(os.path.join(self.shots, "es", "main-screen.png"), "png")
        with contextlib.redirect_stdout(io.StringIO()):
            guide.images(self.site, self.shots)
        self.assertEqual(
            self.page(),
            '<img src="../../images/guide/library.png">'
            '<img src="../../images/guide/organ.png">'
            '<img src="../../images/es/main-screen.png">',
        )

    def test_english_shots_replace_the_committed_images(self):
        write(os.path.join(self.site, "images", "guide", "organ.png"), "old")
        write(os.path.join(self.shots, "en", "guide", "organ.png"), "new")
        with contextlib.redirect_stdout(io.StringIO()):
            guide.images(self.site, self.shots)
        self.assertEqual(read(os.path.join(self.site, "images", "guide", "organ.png")), "new")
        self.assertEqual(self.page(), PAGE)

    def test_shots_of_a_language_without_a_translation_are_refused(self):
        write(os.path.join(self.shots, "de", "guide", "organ.png"), "png")
        with self.assertRaises(SystemExit), contextlib.redirect_stderr(io.StringIO()):
            guide.images(self.site, self.shots)


class SummaryTest(unittest.TestCase):
    def test_pages_follow_the_summary_and_the_readme_is_the_index(self):
        summary = "# Summary\n\n[Introduction](README.md)\n\n- [Library](library.md)\n  - [Sub](sub.md#a)\n"
        self.assertEqual(guide.pages(summary), ["index.html", "library.html", "sub.html"])
        self.assertEqual(guide.summary_entries(summary),
                         [(0, "README.md"), (0, "library.md"), (2, "sub.md#a")])

    def test_a_line_ending_in_a_hyphen_is_reported_outside_code(self):
        text = "una palabra com-\npuesta\n```\ncode-\n```\n"
        problems = guide.hyphen_problems("docs/i18n/es", "x.md", text)
        self.assertEqual(len(problems), 1)
        self.assertIn("x.md:1", problems[0])

    def test_the_notice_names_the_version_and_the_short_commit(self):
        meta = {"notice": "From {version} ({commit}).", "source-version": "v0.2.0",
                "source-commit": "0123456789abcdef0123456789abcdef01234567"}
        self.assertEqual(guide.notice_text(meta), "From v0.2.0 (0123456).")


if __name__ == "__main__":
    unittest.main()
