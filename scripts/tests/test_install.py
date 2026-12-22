"""install.sh を、空の HOME と偽の curl・herdr・sysctl で動かして確かめる。

    /usr/bin/python3 -m unittest discover -s scripts/tests
"""
import contextlib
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
    "curl": 'echo "$4" >>"$HOME/urls"; cp "$RELEASE_DIR/${4##*/}" "$3"',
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
        self.script = INSTALL

    def stamp(self, line):
        """package-release.sh と同じく、release= の行を置き換えた写しを使う。"""
        lines = INSTALL.read_text().split("\n")
        self.assertEqual(lines.count("release=latest/download"), 1)
        self.script = self.work / "install.sh"
        self.script.write_text("\n".join(line if x.startswith("release=") else x for x in lines))

    def executable(self, path, body):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(f"#!/bin/bash\n{body}\n")
        path.chmod(0o755)

    def release(self, version, script="stop_hook.py"):
        package = Path(tempfile.mkdtemp(dir=self.work)) / "mermaidpeek"
        self.executable(
            package / "mermaidpeek.app/Contents/MacOS/mermaidpeek", f"echo mermaidpeek {version}"
        )
        (package / "claude-code").mkdir()
        (package / "claude-code" / script).write_text(version)
        self.dist = self.work / "dist"
        self.dist.mkdir(exist_ok=True)
        zip_file = self.dist / ZIP
        # 前の zip に重ねて書かないように消しておく。
        with contextlib.suppress(FileNotFoundError):
            zip_file.unlink()
        subprocess.run(["ditto", "-c", "-k", "--keepParent", package, zip_file], check=True)
        digest = hashlib.sha256(zip_file.read_bytes()).hexdigest()
        (self.dist / f"{ZIP}.sha256").write_text(f"{digest}  {ZIP}\n")

    def install(self, *arguments, **variables):
        path = f"{self.work}/bin:/usr/bin:/bin:/usr/sbin:/sbin"
        base = {"FAKE_ARM64": "1", "FAKE_HERDR": "ok", "RELEASE_DIR": str(self.dist)}
        return subprocess.run(
            ["/bin/bash", str(self.script), *map(str, arguments)],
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
        hook = {"type": "command", "command": f"python3 {self.integration}/stop_hook.py"}
        settings = {"hooks": {"Stop": [{"hooks": [hook]}]}}
        (self.home / ".claude/settings.json").write_text(json.dumps(settings))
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

    def test_更新の途中で失敗してもアプリと連携のスクリプトは両方とも前の版のまま残る(self):
        self.install()
        self.release("2.0.0")
        failures = {
            "アプリのコピー": ("ditto", "*.app.new"),
            "スクリプトのコピー": ("ditto", "*/claude-code.new"),
            "アプリの入れ替え": ("mv", "*.app"),
            "スクリプトの入れ替え": ("mv", "*/claude-code"),
        }
        for name, (command, destination) in failures.items():
            with self.subTest(name):
                # 新しい版を destination に置くところだけを失敗させる。
                fake = self.work / "bin" / command
                self.executable(
                    fake,
                    f"""case "$1 ${{@: -1}}" in
*.old\\ *) ;;
*\\ {destination}) exit 1 ;;
esac
exec "$(PATH=/usr/bin:/bin command -v {command})" "$@\"""",
                )
                self.assertNotEqual(self.install().returncode, 0)
                fake.unlink()
                self.assertEqual(self.installed_version(), "1.0.0")
                self.assertEqual((self.integration / "stop_hook.py").read_text(), "1.0.0")
                for path in [self.home / "Applications", self.integration.parent]:
                    self.assertEqual(len(list(path.iterdir())), 1)

    def test_前の版を消す途中で止まっても消しかけの版には戻さない(self):
        self.install()
        self.release("2.0.0")
        fake = self.work / "bin/rm"
        self.executable(fake, '[ ! -e "$2" ] || [ "$2" = "${2%.old}" ] || exit 1\nexec /bin/rm "$@"')
        self.assertNotEqual(self.install().returncode, 0)
        fake.unlink()
        self.assertEqual(self.installed_version(), "2.0.0")
        self.assertEqual((self.integration / "stop_hook.py").read_text(), "2.0.0")

    def fail_move_to(self, destination):
        """mv の移動先が destination に合うときだけ失敗させる。"""
        self.executable(
            self.work / "bin/mv",
            f'case "$2" in {destination}) exit 1 ;; esac\nexec /bin/mv "$@"',
        )

    def test_前の実行で残った版があっても次の失敗でそこへは戻さない(self):
        self.install()
        leftover = self.integration.parent / "claude-code.old"
        leftover.mkdir()
        (leftover / "stop_hook.py").write_text("0.9.0")
        self.release("2.0.0")
        self.fail_move_to("*.app.old")
        self.assertNotEqual(self.install().returncode, 0)
        self.assertEqual(self.installed_version(), "1.0.0")
        self.assertEqual((self.integration / "stop_hook.py").read_text(), "1.0.0")

    def test_更新のどの段階で強制終了し次の更新も失敗してもアプリと連携のスクリプトの版はそろう(self):
        kill_at = """count="$(cat "$HOME/count")"
echo $((count - 1)) >"$HOME/count"
[ "$count" != 1 ] || kill -9 $PPID
exec /bin/{command} "$@\""""
        for command in ("mv", "rm"):
            self.executable(self.work / "bin" / command, kill_at.format(command=command))
        count = self.home / "count"

        def update(step=0):
            """step 番目の mv か rm の直前に強制終了する。0 なら最後まで進める。"""
            count.write_text(str(step))
            return self.install().returncode

        broken = f"{'0' * 64}  {ZIP}\n"
        killed = set()
        for step in range(1, 100):
            with self.subTest(step=step):
                self.release("1.0.0")
                self.assertEqual(update(), 0)
                self.release("2.0.0")
                if update(step) == 0:
                    break
                (self.dist / f"{ZIP}.sha256").write_text(broken)
                self.assertNotEqual(update(), 0)
                version = self.installed_version()
                self.assertEqual((self.integration / "stop_hook.py").read_text(), version)
                killed.add(version)
        # 確定の前と後の両方で止められたことを確かめる。
        self.assertEqual(killed, {"1.0.0", "2.0.0"})

    def test_版を埋め込んだスクリプトはzipも照合用のファイルもその版から取る(self):
        self.stamp("release=download/v1.0.0")
        self.assertEqual(self.install().returncode, 0)
        base = "https://github.com/YoshitsuguFujii/mermaidpeek/releases/download/v1.0.0"
        urls = (self.home / "urls").read_text().split()
        self.assertEqual(urls, [f"{base}/{ZIP}", f"{base}/{ZIP}.sha256"])

    def test_Stopのフック以外に名前が出るだけなら足すフックを表示する(self):
        name = "mermaidpeek/claude-code/stop_hook.py"
        cases = {
            "権限": {"permissions": {"allow": [f"Read({name})"]}},
            "ほかのイベント": {"hooks": {"PreToolUse": [{"hooks": [{"command": name}]}]}},
            "文字列でないコマンド": {"hooks": {"Stop": [{"hooks": [{"command": None}]}]}},
        }
        (self.home / ".claude").mkdir()
        for case, settings in cases.items():
            with self.subTest(case):
                (self.home / ".claude/settings.json").write_text(json.dumps(settings))
                result = self.install()
                self.assertIn('"command"', result.stdout)
                self.assertNotIn("Traceback", result.stdout)

    def test_ホームの名前に引用符があってもherdrの設定はJSONとして読める(self):
        self.home = self.work / 'ho"me\\'
        self.home.mkdir()
        self.assertEqual(self.install().returncode, 0)
        config = json.loads((self.home / "herdr-config/config.json").read_text())
        expected = self.home / "Applications/mermaidpeek.app/Contents/MacOS/mermaidpeek"
        self.assertEqual(config, {"mermaidpeek": str(expected)})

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
