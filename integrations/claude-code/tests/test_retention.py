import fcntl
import os
import time
from unittest import mock

from support import SESSION, IntegrationTestCase

import diagram_store

DAY = 24 * 60 * 60
NOW = 1_800_000_000
OTHER_SESSION = "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee"
BLOCK = "```mermaid\npie\n```\n"
EXPIRED = "e" * 32 + ".md"
KEPT = "a" * 32 + ".md"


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
        kept = self.file(KEPT, NOW - 14 * DAY)
        expired = self.file(EXPIRED, NOW - 14 * DAY - 1)
        self.prune()
        self.assertEqual([kept.exists(), expired.exists()], [True, False])

    def test_最後の図が期限切れで消えたセッションはディレクトリごと消え図の残るセッションは残る(self):
        self.file(EXPIRED, NOW - 15 * DAY)
        self.file(KEPT, NOW - DAY, session=SESSION)
        self.prune()
        self.assertEqual([path.name for path in self.root.iterdir()], [SESSION])

    def test_書きかけで残った一時ファイルも保存期間を過ぎたら消える(self):
        temporary = self.file(f".{EXPIRED}.{'0' * 16}", NOW - 15 * DAY)
        self.prune()
        self.assertFalse(temporary.exists())

    def test_symlinkとその先と置き場の形に合わないものは古くても消さない(self):
        old = NOW - 15 * DAY
        outside = self.work / "outside"
        outside.mkdir()
        target = outside / KEPT
        target.write_text(BLOCK)
        os.utime(target, (old, old))
        # セッションの symlink をたどると消えるように、図の名前で置く。
        self.root.mkdir(parents=True)
        (self.root / SESSION).symlink_to(outside)
        link = self.root / OTHER_SESSION / EXPIRED
        link.parent.mkdir()
        link.symlink_to(target)
        os.utime(link, (old, old), follow_symlinks=False)
        unrelated = [
            self.file(EXPIRED, old, session="notes"),
            self.file("notes.txt", old),
            self.file(EXPIRED + ".bak", old),
        ]
        self.prune()
        self.assertTrue(target.exists())
        self.assertTrue(link.is_symlink())
        self.assertEqual([path.exists() for path in unrelated], [True, True, True])

    def test_図を保存するとほかのセッションの期限切れの図が消える(self):
        expired = self.file(EXPIRED, time.time() - 14 * DAY - 1)
        recent = self.file(KEPT, time.time() - 13 * DAY)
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

    def test_消せないセッションがあってもほかの期限切れの図は消しリンクと失敗を伝える(self):
        old = time.time() - 15 * DAY
        sessions = [f"{digit * 8}-bbbb-4ccc-8ddd-eeeeeeeeeeee" for digit in "0123456789"]
        files = [self.file(EXPIRED, old, session=session) for session in sessions]
        # 掃除の順番に左右されないよう、消せないものをいちばん先に見つかるセッションにする。
        blocked = self.root / next(name for name in os.listdir(self.root))
        blocked.chmod(0o500)
        self.addCleanup(blocked.chmod, 0o700)
        link, warning = self.run_hook(BLOCK).split("\n")
        self.assertEqual(len(self.links(link)), 1)
        self.assertIn("古い図を消せません", warning)
        self.assertEqual([path.parent for path in files if path.exists()], [blocked])

    def test_ほかのプロセスが置き場を使い続けていても掃除を見送ってリンクを出す(self):
        expired = self.file(EXPIRED, time.time() - 15 * DAY)
        root = os.open(self.root, os.O_RDONLY)
        self.addCleanup(os.close, root)
        fcntl.flock(root, fcntl.LOCK_SH)
        self.links(self.run_hook(BLOCK))
        self.assertTrue(expired.exists())
