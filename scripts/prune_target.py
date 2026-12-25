#!/usr/bin/env python3
"""Frees disk space in `target/` and `fuzz/target/`.

    scripts/prune_target.py [--minutes 60] [--days 2] [--over GB]

Cargo never deletes what it built before: every change of a feature, of a
dependency or of the toolchain leaves another copy of everything. This deletes

- test, example and program executables, and incremental caches, that no build
  has written for `--minutes`;
- all that a crate left (libraries, build script and its output) when no build
  has looked at it for `--days`. Cargo reads the fingerprint of each crate it
  uses, so the access time of that file says when. Linux and others may write
  that time only once a day: fewer than two days would delete what is in use.

What is missing is built again when it is needed, so nothing is lost but time.
A folder where Cargo is building is left alone, and so is all that Cargo did
not make. With `--over`, nothing is done below that size: the pre-push hook
uses it.
"""

import argparse
import os
import re
import shutil
import sys
import time
from pathlib import Path

try:
    import fcntl
except ImportError:  # Windows
    fcntl = None

HASHED = re.compile(r"-([0-9a-f]{16})(?:\.|$)")
GB = 1024**3


def size(root):
    """The bytes that a folder takes on the disk; a hard link counts once."""
    seen, total = set(), 0
    for folder, _, files in os.walk(root):
        for name in files:
            try:
                stat = os.lstat(os.path.join(folder, name))
            except OSError:
                continue
            if stat.st_nlink > 1:
                if (stat.st_dev, stat.st_ino) in seen:
                    continue
                seen.add((stat.st_dev, stat.st_ino))
            total += getattr(stat, "st_blocks", stat.st_size / 512) * 512
    return total


def profiles(root):
    """The folders where Cargo builds: target/debug, target/<triple>/release…"""
    for folder, folders, _ in os.walk(root):
        if ".fingerprint" in folders:
            folders.clear()
            yield Path(folder)


def entries(folder):
    try:
        return list(os.scandir(folder))
    except OSError:
        return []


def remove(path):
    if os.path.isdir(path) and not os.path.islink(path):
        shutil.rmtree(path, ignore_errors=True)
    else:
        try:
            os.unlink(path)
        except OSError:
            pass


def last_use(unit):
    """When Cargo last wrote or read the fingerprint of a crate."""
    times = [0.0]
    for entry in entries(unit):
        try:
            stat = entry.stat(follow_symlinks=False)
        except OSError:
            continue
        times += [stat.st_atime, stat.st_mtime]
    return max(times)


def written(entry):
    try:
        return entry.stat(follow_symlinks=False).st_mtime
    except OSError:
        return time.time()


def prune_profile(profile, built_before, used_before):
    unused = set()
    for unit in entries(profile / ".fingerprint"):
        found = HASHED.search(unit.name)
        if found and last_use(unit.path) < used_before:
            unused.add(found[1])
    for name in ("deps", "examples", "build", ".fingerprint"):
        for entry in entries(profile / name):
            found = HASHED.search(entry.name)
            if found and found[1] in unused:
                remove(entry.path)
            elif (
                name in ("deps", "examples")
                and entry.is_file(follow_symlinks=False)
                and os.path.splitext(entry.name)[1] in ("", ".exe", ".pdb")
                and written(entry) < built_before
            ):
                remove(entry.path)
    for entry in entries(profile / "incremental"):
        if written(entry) < built_before:
            remove(entry.path)


def prune(root, minutes, days, now=None):
    now = now or time.time()
    for profile in profiles(root):
        try:
            # Cargo holds this lock while it builds.
            with open(profile / ".cargo-lock", "a", encoding="utf-8") as lock:
                if fcntl:
                    fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
                prune_profile(profile, now - minutes * 60, now - days * 86400)
        except OSError:
            print(f"{profile}: in use, left as it is")


def main():
    parser = argparse.ArgumentParser(description="Frees disk space in target/.")
    parser.add_argument("--minutes", type=float, default=60)
    parser.add_argument("--days", type=float, default=2)
    parser.add_argument("--over", type=float, default=0, metavar="GB")
    options = parser.parse_args()
    top = Path(__file__).resolve().parent.parent
    for root in (top / "target", top / "fuzz" / "target"):
        if not root.is_dir():
            continue
        before = size(root)
        if before < options.over * GB:
            continue
        prune(root, options.minutes, options.days)
        name = root.relative_to(top)
        print(f"{name}: {before / GB:.1f} GB -> {size(root) / GB:.1f} GB")
    return 0


if __name__ == "__main__":
    sys.exit(main())
