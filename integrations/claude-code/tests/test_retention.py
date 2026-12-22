import os
import time
from unittest import mock

from support import SESSION, IntegrationTestCase

import diagram_store

DAY = 24 * 60 * 60
NOW = 1_800_000_000
OTHER_SESSION = "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee"
BLOCK = "```mermaid\npie\n```\n"


class RetentionTest(IntegrationTestCase):
    def file(self, name, modified, session=OTHER_SESSION):
        path = self.root / session / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(BLOCK)
        os.utime(path, (modified, modified))
        return path

    def prune(self):
        with mock.patch.dict(os.environ, {"HOME": str(self.home)}):
            diagram_store.prune(NOW)

    def test_ちょうど14日の図は残り1秒過ぎた図は消える(self):
        kept = self.file("kept.md", NOW - 14 * DAY)
        expired = self.file("expired.md", NOW - 14 * DAY - 1)
        self.prune()
        self.assertEqual([kept.exists(), expired.exists()], [True, False])

    def test_空のディレクトリはちょうど14日なら残り1秒過ぎたら消える(self):
        ages = {SESSION: 14 * DAY, OTHER_SESSION: 14 * DAY + 1}
        for session, age in ages.items():
            (self.root / session).mkdir(parents=True)
            os.utime(self.root / session, (NOW - age, NOW - age))
        self.prune()
        self.assertEqual([path.name for path in self.root.iterdir()], [SESSION])

    def test_最後の図が期限切れで消えたセッションはディレクトリごと消える(self):
        path = self.file("expired.md", NOW - 15 * DAY)
        os.utime(path.parent, (NOW - 15 * DAY, NOW - 15 * DAY))
        self.prune()
        self.assertFalse(path.parent.exists())

    def test_symlinkとその先と置き場の形に合わないものは古くても消さない(self):
        old = NOW - 15 * DAY
        outside = self.work / "outside"
        outside.mkdir()
        target = outside / "target.md"
        target.write_text(BLOCK)
        os.utime(target, (old, old))
        self.root.mkdir(parents=True)
        (self.root / SESSION).symlink_to(outside)
        link = self.root / OTHER_SESSION / "link.md"
        link.parent.mkdir()
        link.symlink_to(target)
        os.utime(link, (old, old), follow_symlinks=False)
        unrelated = self.file("note.md", old, session="notes")
        self.prune()
        self.assertTrue(target.exists())
        self.assertTrue(link.is_symlink())
        self.assertTrue(unrelated.exists())

    def test_図を保存するとほかのセッションの期限切れの図が消える(self):
        expired = self.file("expired.md", time.time() - 14 * DAY - 1)
        recent = self.file("recent.md", time.time() - 13 * DAY)
        self.links(self.run_hook(BLOCK))
        self.assertEqual([expired.exists(), recent.exists()], [False, True])

    def test_14日を過ぎた図も同じ図を保存し直すと期間を数え直して残る(self):
        self.run_hook(BLOCK)
        (saved,) = (self.root / SESSION).iterdir()
        old = time.time() - 15 * DAY
        os.utime(saved, (old, old))
        before = int(time.time())
        ((url, _),) = self.links(self.run_hook(BLOCK))
        self.assertGreaterEqual(saved.stat().st_mtime, before)
        self.run_hook("```mermaid\ngraph TD\n```\n", session=OTHER_SESSION)
        self.assert_opens(url, BLOCK)

    def test_掃除に失敗してもリンクは出し失敗も伝える(self):
        expired = self.file("expired.md", time.time() - 15 * DAY)
        expired.parent.chmod(0o500)
        self.addCleanup(expired.parent.chmod, 0o700)
        link, warning = self.run_hook(BLOCK).split("\n")
        self.assertEqual(len(self.links(link)), 1)
        self.assertIn("古い図を消せません", warning)
