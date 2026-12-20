import os
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
import points as p


class Points(unittest.TestCase):
    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.store = self.root / "var/lib/sanctuary-points"
        self.store.mkdir(parents=True)
        for f in ("etc/passwd", "usr/bin/sh", "var/lib/dpkg/status", "home/test/note"):
            path = self.root / f
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text("before")
        context = patch.multiple(p, ROOT=self.root, STORE=self.store, RESERVE=0)
        context.start()
        self.addCleanup(context.stop)
        sync = patch.object(os, "sync")
        sync.start()
        self.addCleanup(sync.stop)

    def test_nested_mount_before_last_entry(self):
        mounts = f"1 0 0:1 / {self.root}/usr/local rw\n2 0 0:2 / /tmp rw"
        with patch.object(Path, "read_text", return_value=mounts):
            with self.assertRaisesRegex(RuntimeError, "Nested mount"):
                p.check_layout()

    def test_roundtrip(self):
        (self.root / "usr/bin/link").symlink_to("sh")
        p.create("manual")
        source = self.root / "usr/bin/sh"
        source.write_text("after")
        p.prepare(p.items()[0].name)
        stage = self.store / "pending"
        self.assertEqual((stage / "usr/bin/link").read_text(), "before")
        self.assertFalse((stage / "home").exists())
        self.assertEqual(source.read_text(), "after")
        self.assertEqual(len((stage / "order").read_text().splitlines()), 3)
        with self.assertRaises(RuntimeError):
            p.create("daily")

    def test_changed_credentials_and_corruption(self):
        p.create("daily")
        src = p.items()[0]
        account = self.root / "etc/passwd"
        account.write_text("changed")
        with self.assertRaisesRegex(RuntimeError, "account"):
            p.prepare(src.name)
        account.write_text("before")
        (src / "system.tar.zst").write_bytes(b"bad")
        with self.assertRaisesRegex(RuntimeError, "Damaged"):
            p.prepare(src.name)
        self.assertFalse((self.store / "pending").exists())

    def test_retention_and_hook(self):
        for i in range(4):
            (self.store / f"2000010{i+1}-000000-manual").mkdir()
        (self.store / "other").mkdir()
        p.create("apt")
        p.create("apt")
        self.assertEqual(len(p.items()), 4)
        self.assertTrue((self.store / "other").exists())
        self.assertFalse((self.store / "20000101-000000-manual").exists())
        with self.assertRaises(RuntimeError):
            p.prepare("../../tmp")


if __name__ == "__main__":
    unittest.main()
