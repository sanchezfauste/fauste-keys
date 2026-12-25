"""Tests of scripts/prune_target.py. Run with
`python3 -m unittest discover -s scripts/tests`."""

import os
import sys
import tempfile
import time
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import prune_target  # noqa: E402

OLD, NEW = "0123456789abcdef", "fedcba9876543210"
HOUR = 3600


class Prune(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.now = time.time()

    def file(self, path, hours, read=None):
        path = self.root / path
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("x", encoding="utf-8")
        wrote = self.now - hours * HOUR
        os.utime(path, (self.now - read * HOUR if read is not None else wrote, wrote))
        os.utime(path.parent, (wrote, wrote))
        return path

    def prune(self):
        prune_target.prune(self.root, 60, 2, self.now)

    def left(self):
        return {str(p.relative_to(self.root)) for p in self.root.rglob("*") if p.is_file()} - {
            "debug/.cargo-lock"
        }

    def test_what_no_build_used_for_days_goes_whole(self):
        self.file(f"debug/.fingerprint/a-{OLD}/lib-a", 100)
        self.file(f"debug/deps/liba-{OLD}.rlib", 100)
        self.file(f"debug/build/a-{OLD}/out/made.rs", 100)
        self.prune()
        self.assertEqual(self.left(), set())

    def test_an_old_library_that_is_still_read_stays(self):
        self.file(f"debug/.fingerprint/a-{NEW}/lib-a", 100, read=20)
        self.file(f"debug/deps/liba-{NEW}.rlib", 100)
        before = self.left()
        self.prune()
        self.assertEqual(self.left(), before)

    def test_old_executables_and_caches_go_and_new_ones_stay(self):
        self.file(f"debug/.fingerprint/a-{NEW}/test-a", 3)
        self.file(f"debug/deps/a-{NEW}", 3)
        self.file(f"debug/deps/a-{NEW}.d", 3)
        self.file(f"debug/deps/b-{NEW}", 0)
        self.file("debug/incremental/a-1abc/s", 3)
        self.file("debug/incremental/b-1abc/s", 0)
        self.prune()
        self.assertEqual(
            self.left(),
            {
                f"debug/.fingerprint/a-{NEW}/test-a",
                f"debug/deps/a-{NEW}.d",
                f"debug/deps/b-{NEW}",
                "debug/incremental/b-1abc/s",
            },
        )

    def test_what_cargo_did_not_make_stays(self):
        self.file(f"debug/.fingerprint/a-{OLD}/lib-a", 100)
        self.file("tools/bin/tool", 900)
        self.file("debug/fauste", 900)
        self.prune()
        self.assertEqual(self.left(), {"tools/bin/tool", "debug/fauste"})

    @unittest.skipUnless(prune_target.fcntl, "needs file locks")
    def test_a_folder_in_use_is_left(self):
        self.file(f"debug/.fingerprint/a-{OLD}/lib-a", 100)
        lock = self.file("debug/.cargo-lock", 0)
        with open(lock, "a", encoding="utf-8") as held:
            prune_target.fcntl.flock(held, prune_target.fcntl.LOCK_EX)
            self.prune()
        self.assertIn(f"debug/.fingerprint/a-{OLD}/lib-a", self.left())


if __name__ == "__main__":
    unittest.main()
