import json
import os
import re
import subprocess

from support import (
    FOREIGN_OWNER_LAUNCHER,
    INTEGRATION,
    SESSION,
    IntegrationTestCase,
    real_mermaidpeek,
)

BLOCK = "```mermaid\ngraph TD\nA-->B\n```\n"


class OpenDiagramTest(IntegrationTestCase):
    def setUp(self):
        super().setUp()
        ((self.url, _),) = self.links(self.run_hook(BLOCK))
        (self.file,) = (self.root / SESSION).iterdir()

    def test_リンクの図をMarkdownと明示した一時表示で開く(self):
        self.assert_opens(self.url, BLOCK)

    def test_フックが出すURLはプラグインのリンクの条件に合う(self):
        manifest = (INTEGRATION / "herdr-plugin.toml").read_text()
        (pattern,) = re.findall(r"^pattern = '(.*)'$", manifest, re.MULTILINE)
        self.assertRegex(self.url, pattern)

    def test_実物のmermaidpeekが渡す引数と保存した図を受け付ける(self):
        _, viewer, _ = self.click(self.url)
        command = [real_mermaidpeek(), *viewer["arguments"], "--check"]
        checked = subprocess.run(command, input=viewer["stdin"].encode(), capture_output=True)
        self.assertEqual((checked.returncode, checked.stderr), (0, b""))

    def test_PYTHONPATHに標準ライブラリと同じ名前のファイルがあっても開ける(self):
        shadow = self.work / "shadow"
        shadow.mkdir()
        (shadow / "secrets.py").write_text("raise SystemExit('別の secrets')")
        code, viewer, _ = self.click(self.url, variables={"PYTHONPATH": str(shadow)})
        self.assertEqual((code, viewer["stdin"]), (0, BLOCK))

    def test_決まった形でないURLは開かず通知する(self):
        name = self.file.name
        base = "http://127.0.0.1:9/mermaidpeek"
        (self.home / ".cache" / name).write_text("置き場の外")
        for url in [
            "",
            f"{base}/{SESSION}/../{SESSION}/{name}",
            f"{base}/../{name}",
            f"{base}/%2e%2e/{name}",
            f"{base}/{SESSION}/%2e%2e/{name}",
            f"{base}/{SESSION}/x/{name}",
            f"{base}/{SESSION}//{name}",
            f"{base}//{SESSION}/{name}",
            f"{self.url}\n",
            f"{self.url}/",
            f"{self.url}?x=1",
            f"{self.url}#x",
            f"{base}/{SESSION}\n/{name}",
            f"{base}/{SESSION}/{name[:-3]}",
            f"{base}/{SESSION}/{name[1:]}",
            f"{base}/{SESSION}/0{name}",
            f"{base}/{SESSION}/{name.upper()}",
            f"{base}/{SESSION[1:]}/{name}",
            f"{base}/{SESSION}/{'１' * 32}.md",
            self.url.replace("127.0.0.1", "example.com"),
            self.url.replace("127.0.0.1", "127.0.0.2"),
            self.url.replace(":9/", ":90/"),
            self.url.replace("http:", "https:"),
            f"x{self.url}",
        ]:
            with self.subTest(url):
                self.assert_refuses(url, "リンクの形ではありません")

    def test_保存期間を過ぎて消えた図は開かず通知する(self):
        self.file.unlink()
        self.assert_refuses(self.url, "14 日")
        self.file.parent.rmdir()
        self.assert_refuses(self.url, "14 日")

    def test_置き場の途中かファイルがsymlinkなら開かず通知する(self):
        for path in [self.root, self.root / SESSION, self.file]:
            with self.subTest(path.name):
                moved = self.work / "moved"
                path.rename(moved)
                path.symlink_to(moved)
                self.assert_refuses(self.url, "読めません")
                path.unlink()
                moved.rename(path)
        self.assert_opens(self.url, BLOCK)

    def test_持ち主が違う置き場やファイルは開かず通知する(self):
        for path in [self.root, self.root / SESSION, self.file]:
            with self.subTest(path.name):
                self.assert_refuses(
                    self.url,
                    "持ち主が違います",
                    launcher=FOREIGN_OWNER_LAUNCHER,
                    variables={"FOREIGN_INODE": str(path.stat().st_ino)},
                )

    def test_通常のファイルでなければ待たずに開くのをやめて通知する(self):
        self.file.unlink()
        os.mkfifo(self.file)
        self.assert_refuses(self.url, "通常のファイルではありません")

    def test_mermaidpeekの設定を使えないときはPATHから探さず通知する(self):
        missing = json.dumps({"mermaidpeek": str(self.work / "none")})
        cases = {
            "設定ファイルが無い": (False, "設定ファイル"),
            "JSON でない": ("{", "設定ファイル"),
            "オブジェクトでない": ("[]", "設定ファイル"),
            "項目が無い": ("{}", "設定ファイル"),
            "文字列でない": ('{"mermaidpeek": 1}', "絶対パスではありません"),
            "絶対パスでない": ('{"mermaidpeek": "mermaidpeek"}', "絶対パスではありません"),
            "NUL を含む": ('{"mermaidpeek": "/x\\u0000"}', "起動できません"),
            "実行ファイルが無い": (missing, "起動できません"),
        }
        for name, (config, reason) in cases.items():
            with self.subTest(name):
                self.assert_refuses(
                    self.url,
                    reason,
                    config=config,
                    variables={"PATH": str(self.work / "bin")},
                )

    def test_mermaidpeekが失敗したらその理由を1行で通知する(self):
        for exit_code in ("1", "2"):
            with self.subTest(exit_code):
                stderr = "failed \x1b[31mto\u2028 render\nmore\n"
                code, _, notification = self.click(
                    self.url, variables={"FAKE_EXIT": exit_code, "FAKE_STDERR": stderr}
                )
                self.assertNotEqual(code, 0)
                self.assert_notified(notification, "failed [31mto render")
                self.assertNotIn("more", notification["arguments"][4])
