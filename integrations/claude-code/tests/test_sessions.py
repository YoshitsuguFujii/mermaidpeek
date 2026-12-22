import fcntl
import os
import subprocess
import uuid

from support import IntegrationTestCase

SESSIONS = 24
REPLIES = 3
SHARED = "```mermaid\npie\n```\n"


def diagram(session, reply, number):
    return f"```mermaid\ngraph TD\nA[{session} {reply}-{number}]\n```\n"


class ConcurrentSessionsTest(IntegrationTestCase):
    def test_掃除の間は保存を待ち終わってから図を保存する(self):
        self.root.mkdir(parents=True)
        root = os.open(self.root, os.O_RDONLY)
        self.addCleanup(os.close, root)
        fcntl.flock(root, fcntl.LOCK_EX)
        hook = self.start_hook(SHARED)
        with self.assertRaises(subprocess.TimeoutExpired):
            hook.wait(timeout=2)
        self.assertEqual(list(self.root.iterdir()), [])
        fcntl.flock(root, fcntl.LOCK_UN)
        self.assertEqual(len(self.links(self.finish_hook(hook))), 1)

    def test_多数のセッションが同時に保存しても各リンクは自分のセッションの自分の図を開く(self):
        sessions = [str(uuid.uuid4()) for _ in range(SESSIONS)]
        # 掃除が消す空のディレクトリを先に置き、保存とほかのセッションの掃除を重ねる。
        for session in sessions:
            (self.root / session).mkdir(parents=True)

        hooks = []
        for reply in range(REPLIES):
            for session in sessions:
                blocks = [diagram(session, reply, 1), diagram(session, reply, 2), SHARED]
                hooks.append((session, blocks, self.start_hook("\n".join(blocks), session=session)))

        clicks = []
        for session, blocks, process in hooks:
            links = self.links(self.finish_hook(process))
            self.assertEqual(len(links), len(blocks))
            for (url, _), block in zip(links, blocks):
                self.assertIn(f"/{session}/", url)
                clicks.append((url, block))

        for start in range(0, len(clicks), 48):
            batch = [(block, self.start_click(url)) for url, block in clicks[start : start + 48]]
            for block, started in batch:
                code, viewer, notification = self.finish_click(started)
                self.assertEqual((code, viewer["stdin"], notification), (0, block, None))
