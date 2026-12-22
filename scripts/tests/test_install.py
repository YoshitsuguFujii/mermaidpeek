"""install.sh を、空の HOME と偽の curl・herdr・sysctl で動かして確かめる。

    /usr/bin/python3 -m unittest discover -s scripts/tests
"""
import hashlib
import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

INSTALL = Path(__file__).resolve().parent.parent / "install.sh"
ZIP = "mermaidpeek-macos-arm64.zip"

FAKES = {
    "sysctl": 'echo "$FAKE_ARM64"',
    # curl -fsSL -o <保存先> <URL> の URL の末尾を、配布物のディレクトリから渡す。
    "curl": 'cp "$RELEASE_DIR/${4##*/}" "$3"',
    "herdr": """
[ "$FAKE_HERDR" = ok ] || exit 1
[ "$2" != link ] || echo "$3" >>"$HOME/linked"
[ "$2" != config-dir ] || echo "$HOME/herdr-config"
""",
}


class InstallTest(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.work = Path(directory.name).resolve()
        self.home = self.work / "home"
        self.home.mkdir()
        self.binary = self.home / "Applications/mermaidpeek.app/Contents/MacOS/mermaidpeek"
        self.integration = self.home / ".local/share/mermaidpeek/claude-code"
        for name, body in FAKES.items():
            self.executable(self.work / "bin" / name, body)
        self.release("1.0.0")

    def executable(self, path, body):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(f"#!/bin/bash\n{body}\n")
        path.chmod(0o755)

    def release(self, version, script="stop_hook.py"):
        package = self.work / f"package-{version}" / "mermaidpeek"
        self.executable(
            package / "mermaidpeek.app/Contents/MacOS/mermaidpeek", f"echo mermaidpeek {version}"
        )
        (package / "claude-code").mkdir()
        (package / "claude-code" / script).write_text(version)
        self.dist = self.work / "dist"
        self.dist.mkdir(exist_ok=True)
        zip_file = self.dist / ZIP
        subprocess.run(["ditto", "-c", "-k", "--keepParent", package, zip_file], check=True)
        digest = hashlib.sha256(zip_file.read_bytes()).hexdigest()
        (self.dist / f"{ZIP}.sha256").write_text(f"{digest}  {ZIP}\n")

    def install(self, *arguments, **variables):
        path = f"{self.work}/bin:/usr/bin:/bin:/usr/sbin:/sbin"
        base = {"FAKE_ARM64": "1", "FAKE_HERDR": "ok", "RELEASE_DIR": str(self.dist)}
        return subprocess.run(
            ["/bin/bash", str(INSTALL), *map(str, arguments)],
            env={"HOME": str(self.home), "PATH": path, **base, **variables},
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            universal_newlines=True,
        )

    def installed_version(self):
        return subprocess.check_output([str(self.binary)], universal_newlines=True).split()[-1]

    def test_ダウンロードして配置しherdrに登録し足すフックを表示する(self):
        result = self.install()
        self.assertEqual(result.returncode, 0, result.stdout)
        self.assertEqual(self.installed_version(), "1.0.0")
        self.assertEqual((self.home / "linked").read_text().strip(), str(self.integration))
        config = json.loads((self.home / "herdr-config/config.json").read_text())
        self.assertEqual(config, {"mermaidpeek": str(self.binary)})
        settings = json.loads("{" + result.stdout[result.stdout.index('"hooks": {') :] + "}")
        self.assertIn("stop_hook.py", settings["hooks"]["Stop"][0]["hooks"][0]["command"])
        self.assertFalse((self.home / ".claude").exists())

    def test_もう一度実行すると新しい版だけになり設定済みのフックは表示しない(self):
        self.install()
        (self.home / ".claude").mkdir()
        (self.home / ".claude/settings.json").write_text("mermaidpeek/claude-code/stop_hook.py")
        self.release("2.0.0", script="renamed.py")
        result = self.install()
        self.assertEqual(self.installed_version(), "2.0.0")
        self.assertEqual([path.name for path in self.integration.iterdir()], ["renamed.py"])
        self.assertIn("設定済み", result.stdout)
        self.assertNotIn('"command"', result.stdout)

    def test_照合が合わなければ配置済みの版を残して止まる(self):
        self.install()
        self.release("2.0.0")
        (self.dist / f"{ZIP}.sha256").write_text(f"{'0' * 64}  {ZIP}\n")
        self.assertNotEqual(self.install().returncode, 0)
        self.assertEqual(self.installed_version(), "1.0.0")

    def test_コピーに失敗しても配置済みの版が残る(self):
        self.install()
        self.release("2.0.0")
        self.executable(
            self.work / "bin/ditto", '[ "$1" = -x ] || exit 1\nexec /usr/bin/ditto "$@"'
        )
        self.assertNotEqual(self.install().returncode, 0)
        self.assertEqual(self.installed_version(), "1.0.0")

    def test_Appleシリコンでなければダウンロードせず手元のzipなら配置する(self):
        result = self.install(FAKE_ARM64="")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("package-release.sh", result.stdout)
        self.assertFalse(self.binary.exists())
        self.assertEqual(self.install(self.dist / ZIP, FAKE_ARM64="").returncode, 0)
        self.assertEqual(self.installed_version(), "1.0.0")

    def test_herdrが無いか登録に失敗してもやり直し方と足すフックを表示する(self):
        failed = self.install(FAKE_HERDR="fail")
        (self.work / "bin/herdr").unlink()
        missing = self.install()
        for name, result in {"登録に失敗": failed, "herdr が無い": missing}.items():
            with self.subTest(name):
                self.assertEqual(result.returncode, 0)
                self.assertIn("もう一度実行してください", result.stdout)
                self.assertIn('"command"', result.stdout)


if __name__ == "__main__":
    unittest.main()
