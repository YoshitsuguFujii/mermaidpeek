"""スクリプトを、利用者の環境から切り離した HOME でプロセスとして動かすための土台。

    cargo build
    /usr/bin/python3 -m unittest discover -s integrations/claude-code/tests
"""
import json
import os
import re
import subprocess
import sys
import tempfile
import unittest
import uuid
from pathlib import Path

INTEGRATION = Path(__file__).resolve().parent.parent
REPOSITORY = INTEGRATION.parent.parent
PYTHON = ("/usr/bin/python3", "-E")
SESSION = "11111111-2222-4333-8444-555555555555"

sys.path.insert(0, str(INTEGRATION))

LINK = re.compile(r"\x1b\]8;;([^\x1b]*)\x1b\\([^\x1b]*)\x1b\]8;;\x1b\\")

# 受け取った引数と標準入力を書き残す、mermaidpeek と herdr の代わり。
RECORDER = """#!/usr/bin/python3
import json, os, sys, time
name = os.path.basename(sys.argv[0])
stdin = "" if name == "herdr" else sys.stdin.buffer.read().decode()
with open(os.path.join(os.environ["RECORD_DIR"], name + ".json"), "w") as file:
    json.dump({"arguments": sys.argv[1:], "stdin": stdin}, file)
if name == "mermaidpeek":
    time.sleep(float(os.environ.get("FAKE_SLEEP", "0")))
    sys.stdout.write(os.environ.get("FAKE_STDOUT", ""))
    sys.stderr.write(os.environ.get("FAKE_STDERR", ""))
    sys.exit(int(os.environ.get("FAKE_EXIT", "0")))
"""

# 持ち主の違うファイルは root でないと作れないので、FOREIGN_INODE の持ち主だけを変えて見せる。
FOREIGN_OWNER_LAUNCHER = [
    *PYTHON,
    "-c",
    """
import os, runpy, sys
real_fstat = os.fstat
def fstat(fd):
    status = real_fstat(fd)
    if status.st_ino != int(os.environ["FOREIGN_INODE"]):
        return status
    return os.stat_result(status[:4] + (status.st_uid + 1,) + status[5:10])
os.fstat = fstat
del sys.argv[0]
sys.path.insert(0, os.path.dirname(sys.argv[0]))
runpy.run_path(sys.argv[0], run_name="__main__")
""",
]


def umask_launcher(mask):
    # 起動の前に umask を変えると、/usr/bin/python3 の起動役が作る共有のキャッシュにも効いてしまう。
    code = """
import os, runpy, sys
os.umask(int(sys.argv[1]))
del sys.argv[:2]
sys.path.insert(0, os.path.dirname(sys.argv[0]))
runpy.run_path(sys.argv[0], run_name="__main__")
"""
    return [*PYTHON, "-c", code, str(mask)]


def real_mermaidpeek():
    built = [REPOSITORY / "target" / profile / "mermaidpeek" for profile in ("release", "debug")]
    built = [path for path in built if path.exists()]
    if not built:
        raise AssertionError("mermaidpeek の実行ファイルがありません。先に cargo build を実行してください")
    return str(max(built, key=lambda path: path.stat().st_mtime))


class IntegrationTestCase(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.work = Path(directory.name).resolve()
        self.home = self.work / "home"
        self.home.mkdir()
        self.root = self.home / ".cache" / "mermaidpeek"
        self.fake_mermaidpeek = self.recorder("mermaidpeek")
        self.fake_herdr = self.recorder("herdr")

    def recorder(self, name):
        path = self.work / "bin" / name
        path.parent.mkdir(exist_ok=True)
        path.write_text(RECORDER)
        path.chmod(0o755)
        return str(path)

    def start(self, command, variables):
        base = {"HOME": str(self.home), "PATH": "/usr/bin:/bin", "HERDR_ENV": "1"}
        return subprocess.Popen(
            command,
            env={**base, **variables},
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )

    def start_hook(
        self, reply, session=SESSION, arguments=None, variables={}, launcher=PYTHON
    ):
        if arguments is None:
            arguments = ["--mermaidpeek", real_mermaidpeek()]
        process = self.start(
            [*launcher, str(INTEGRATION / "stop_hook.py"), *arguments],
            {"RECORD_DIR": str(self.work), **variables},
        )
        event = {"session_id": session, "last_assistant_message": reply}
        process.stdin.write(json.dumps(event).encode())
        process.stdin.close()
        process.stdin = None
        return process

    def finish_hook(self, process):
        """フックが画面に出す文字を返す。何も出さなければ None。"""
        stdout, stderr = process.communicate(timeout=30)
        self.assertEqual((process.returncode, stderr), (0, b""))
        return json.loads(stdout)["systemMessage"] if stdout else None

    def run_hook(self, reply, **options):
        return self.finish_hook(self.start_hook(reply, **options))

    def links(self, message):
        """画面の文字から（URL, 見える文字）を取り出す。リンクでない行があれば失敗にする。"""
        matches = [LINK.fullmatch(line) for line in (message or "").split("\n")]
        self.assertNotIn(None, matches, repr(message))
        return [match.groups() for match in matches]

    def start_click(self, url, config=None, variables={}, launcher=None):
        """クリックを始め、プロセスと、偽物の記録が入るディレクトリを返す。config が False なら設定を置かない。"""
        record = self.work / f"click-{uuid.uuid4()}"
        config_dir = record / "config"
        config_dir.mkdir(parents=True)
        if config is None:
            config = json.dumps({"mermaidpeek": self.fake_mermaidpeek})
        if config is not False:
            (config_dir / "config.json").write_text(config)
        *interpreter, script = plugin_command()
        process = self.start(
            [*(launcher or interpreter), str(INTEGRATION / script)],
            {
                "RECORD_DIR": str(record),
                "HERDR_BIN_PATH": self.fake_herdr,
                "HERDR_PLUGIN_CONFIG_DIR": str(config_dir),
                "HERDR_PLUGIN_CLICKED_URL": url,
                **variables,
            },
        )
        return process, record

    def finish_click(self, started):
        """（終了コード, mermaidpeek の記録, herdr の記録）。起動しなかったものは None。"""
        process, record = started
        process.communicate(timeout=30)
        return process.returncode, read_record(record, "mermaidpeek"), read_record(record, "herdr")

    def click(self, url, **options):
        return self.finish_click(self.start_click(url, **options))

    def assert_opens(self, url, block):
        arguments = ["--transient", "--format", "markdown", "-"]
        self.assertEqual(self.click(url), (0, {"arguments": arguments, "stdin": block}, None))

    def assert_refuses(self, url, reason, **options):
        """mermaidpeek を起動せず、理由を herdr の通知で伝えて失敗することを確かめる。"""
        code, viewer, notification = self.click(url, **options)
        self.assertNotEqual(code, 0)
        self.assertIsNone(viewer)
        self.assert_notified(notification, reason)

    def assert_notified(self, notification, reason):
        self.assertIsNotNone(notification)
        arguments = notification["arguments"]
        self.assertEqual(arguments[:2] + arguments[3:4], ["notification", "show", "--body"])
        self.assertIn(reason, arguments[4])


def plugin_command():
    """herdr がクリックで動かすコマンド。"""
    manifest = (INTEGRATION / "herdr-plugin.toml").read_text()
    (command,) = re.findall(r"^command = (\[.*\])$", manifest, re.MULTILINE)
    return json.loads(command)


def read_record(directory, name):
    path = directory / f"{name}.json"
    return json.loads(path.read_text()) if path.exists() else None


def mode(path):
    return oct(os.stat(path).st_mode & 0o7777)
