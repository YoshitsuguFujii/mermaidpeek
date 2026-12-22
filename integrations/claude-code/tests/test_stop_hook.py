import subprocess

from support import (
    FOREIGN_OWNER_LAUNCHER,
    SESSION,
    IntegrationTestCase,
    mode,
    read_record,
    real_mermaidpeek,
    umask_launcher,
)

BLOCK = "```mermaid\ngraph TD\nA-->B\n```\n"


class LinksTest(IntegrationTestCase):
    def test_図ごとに番号と説明の付いたリンクが1行ずつ出る(self):
        message = self.run_hook(f'説明です。\n\n{BLOCK}\n次の図\n\n```mermaid\npie\n"a" : 1\n```\n')
        links = self.links(message)
        self.assertEqual(
            [text for _, text in links],
            ["📊 図1を開く（Ctrl+クリック） graph TD", "📊 図2を開く（Ctrl+クリック） pie"],
        )
        for url, _ in links:
            self.assertRegex(
                url, rf"\Ahttp://127\.0\.0\.1:9/mermaidpeek/{SESSION}/[0-9a-f]{{32}}\.md\Z"
            )

    def test_表示の上限を超える数の図では収まる分のリンクと省いた数を出す(self):
        # Claude Code は、10,000 文字を超えた systemMessage を短いプレビューに置き換える。
        def length(text):
            return len(text.encode("utf-16-le")) // 2

        def reply(count):
            return "".join(f"```mermaid\npie\ntitle {number:03}\n```\n" for number in range(count))

        *lines, omitted = self.run_hook(reply(100)).split("\n")
        shown = self.links("\n".join(lines))
        self.assertEqual(
            [text for _, text in shown],
            [f"📊 図{number}を開く（Ctrl+クリック） pie" for number in range(1, len(shown) + 1)],
        )
        self.assertEqual(
            omitted, f"mermaidpeek: 表示できる量を超えるので、残り {100 - len(shown)} 個の図のリンクを省きました"
        )
        message = "\n".join([*lines, omitted])
        self.assertLessEqual(length(message), 10_000)
        self.assertGreater(length(message) + length(lines[-1]) + 1, 10_000)

        # 2 桁の番号のリンクはどれも同じ長さなので、省かずに収まる最大の数を計算できる。
        nine = length("\n".join(lines[:9]))
        fits = 9 + (10_000 - nine) // (length(lines[9]) + 1)
        self.assertEqual(len(self.links(self.run_hook(reply(fits)))), fits)
        self.assertIn("省きました", self.run_hook(reply(fits + 1)))

    def test_図の無い返答では何も出さず置き場も作らない(self):
        replies = {
            "文章だけ": "mermaid の話だけで、図はありません。",
            "空の返答": "",
            "返答なし": None,
            "ほかの言語のコードブロックの中": f"````markdown\n{BLOCK}````\n",
            "HTML コメントの中": f"<!--\n{BLOCK}-->\n",
        }
        for name, reply in replies.items():
            with self.subTest(name):
                self.assertIsNone(self.run_hook(reply))
        self.assertFalse(self.root.exists())

    def test_mermaidの語が無い返答ではmermaidpeekを起動しない(self):
        fake = ["--mermaidpeek", self.fake_mermaidpeek]
        self.assertIsNone(self.run_hook("説明\n```rust\n```\n", arguments=fake))
        self.assertIsNone(read_record(self.work, "mermaidpeek"))

    def test_BOMで始まる返答の1行目の図にもリンクが出る(self):
        self.assertEqual(len(self.links(self.run_hook(f"\ufeff{BLOCK}"))), 1)

    def test_herdrの外では図があっても何も出さず置き場も作らない(self):
        self.assertIsNone(self.run_hook(BLOCK, variables={"HERDR_ENV": ""}))
        self.assertFalse(self.root.exists())

    def test_説明に含まれるエスケープや改行の文字は画面に出ない(self):
        hostile = "graph TD\x1b]8;;http://evil.example/\x1b\\\x07\u202e\u2028\u2029\u200bX"
        links = self.links(self.run_hook(f"```mermaid\n{hostile}\n```\n"))
        self.assertEqual(
            [text for _, text in links],
            ["📊 図1を開く（Ctrl+クリック） graph TD]8;;http://evil.example/\\X"],
        )

    def test_図の判定にはMarkdownと明示した一覧を使い返答をそのまま渡す(self):
        reply = f"前置き\n{BLOCK}"
        self.run_hook(
            reply,
            arguments=["--mermaidpeek", self.fake_mermaidpeek],
            variables={"FAKE_STDOUT": "1\t2-5\tgraph TD\n"},
        )
        self.assertEqual(
            read_record(self.work, "mermaidpeek"),
            {"arguments": ["--format", "markdown", "--list", "-"], "stdin": reply},
        )


class SavedBlockTest(IntegrationTestCase):
    def saved_blocks(self, reply):
        names = [url.rsplit("/", 1)[1] for url, _ in self.links(self.run_hook(reply))]
        return [(self.root / SESSION / name).read_bytes().decode() for name in names]

    def assert_one_diagram(self, block):
        """実物の mermaidpeek が、保存したブロックを 1 つの図として読めることを確かめる。"""
        command = [real_mermaidpeek(), "--format", "markdown", "--list", "-"]
        listed = subprocess.run(command, input=block.encode(), capture_output=True, check=True)
        lines = block.count("\n")
        self.assertRegex(listed.stdout.decode(), rf"\A1\t1-{lines}\t[^\n]*\n\Z")

    def test_図のコードブロックだけを囲みの行ごと保存する(self):
        blocks = {
            "基本": BLOCK,
            "字下げ": "   ```mermaid\n   pie\n   ```\n",
            "長いチルダの囲み": "~~~~Mermaid\npie\n~~~\n~~~~\n",
            "CRLF": "```mermaid\r\npie\r\n```\r\n",
            "改行に似た文字": "```mermaid\npie\x0b\x0c\u0085\u2028title x\ry\n```\n",
        }
        for name, block in blocks.items():
            with self.subTest(name):
                reply = f"秘密の前置き\u2028\x0c\n{block}秘密の後書き\n"
                self.assertEqual(self.saved_blocks(reply), [block])
                self.assert_one_diagram(block)
        files = [path for path in self.root.rglob("*") if path.is_file()]
        self.assertEqual(len(files), len(blocks))
        self.assertNotIn("秘密", "".join(path.read_bytes().decode() for path in files))

    def test_閉じ忘れた図は返答の最後まで保存する(self):
        block = "```mermaid\npie\n"
        self.assertEqual(self.saved_blocks(f"前置き\n{block[:-1]}"), [block])
        self.assert_one_diagram(block)

    def test_UTF8にできない文字を含む返答でも図を保存する(self):
        self.assertEqual(self.saved_blocks(f"\ud800\n{BLOCK}"), [BLOCK])

    def test_同じ図は何度保存しても1つの場所にまとまる(self):
        first = self.links(self.run_hook(BLOCK))
        second = self.links(self.run_hook(f"別の返答\n{BLOCK}"))
        self.assertEqual(first, second)
        self.assertEqual(len(list((self.root / SESSION).iterdir())), 1)


class PermissionTest(IntegrationTestCase):
    def assert_private(self):
        (file,) = (self.root / SESSION).iterdir()
        self.assertEqual(
            [mode(self.root), mode(self.root / SESSION), mode(file)], ["0o700", "0o700", "0o600"]
        )

    def test_umaskが緩くてもディレクトリは700でファイルは600になる(self):
        self.run_hook(BLOCK, launcher=umask_launcher(0))
        self.assert_private()

    def test_umaskが所有者の権限を削ってもディレクトリは700でファイルは600になる(self):
        self.run_hook(BLOCK, launcher=umask_launcher(0o777))
        self.assert_private()

    def test_緩い権限で残っているディレクトリとファイルを700と600に直す(self):
        self.run_hook(BLOCK)
        (file,) = (self.root / SESSION).iterdir()
        self.root.chmod(0o755)
        (self.root / SESSION).chmod(0o755)
        file.chmod(0o644)
        self.run_hook(BLOCK)
        self.assert_private()


class FailureTest(IntegrationTestCase):
    def assert_reported(self, message, reason):
        self.assertIsNotNone(message)
        self.assertIn(reason, message)
        self.assertNotIn("\x1b", message)
        self.assertNotIn("\n", message)

    def test_mermaidpeekを使えないときはPATHから探さず理由を画面に出す(self):
        not_executable = self.work / "plain.txt"
        not_executable.write_text("")
        cases = {
            "絶対パスでない": (["--mermaidpeek", "mermaidpeek"], "絶対パスではありません"),
            "ファイルが無い": (["--mermaidpeek", str(self.work / "none")], "起動できません"),
            "実行できない": (["--mermaidpeek", str(not_executable)], "起動できません"),
            "指定が無い": ([], "--mermaidpeek"),
            "引数の名前が違う": (["--other", self.fake_mermaidpeek], "--mermaidpeek"),
            "引数が多い": (["--mermaidpeek", self.fake_mermaidpeek, "x"], "--mermaidpeek"),
        }
        for name, (arguments, reason) in cases.items():
            with self.subTest(name):
                message = self.run_hook(
                    BLOCK, arguments=arguments, variables={"PATH": str(self.work / "bin")}
                )
                self.assert_reported(message, reason)
                self.assertIsNone(read_record(self.work, "mermaidpeek"))

    def test_図の一覧を得られないときは理由を画面に出す(self):
        cases = {
            "失敗": ({"FAKE_EXIT": "1", "FAKE_STDERR": "壊れた\x1b[31m\n2 行目\n"}, "壊れた"),
            "先に別のログが出る失敗": (
                {"FAKE_EXIT": "1", "FAKE_STDERR": "log\nmermaidpeek: warn\nmermaidpeek: 本当の理由\n"},
                "本当の理由",
            ),
            "引数の誤り": ({"FAKE_EXIT": "2", "FAKE_STDERR": "error: unexpected"}, "unexpected"),
            "違う形の出力": ({"FAKE_STDOUT": "hello\n"}, "一覧を読めません"),
            "終わらない": ({"FAKE_SLEEP": "60"}, "秒たっても終わりません"),
        }
        for name, (variables, reason) in cases.items():
            with self.subTest(name):
                message = self.run_hook(
                    BLOCK,
                    arguments=["--mermaidpeek", self.fake_mermaidpeek],
                    variables=variables,
                )
                self.assert_reported(message, reason)
        self.assertFalse(self.root.exists())

    def test_セッションIDの形が違うときは保存せず理由を画面に出す(self):
        for session in ["../../escape", SESSION + "\n", SESSION.replace("5", "A")]:
            with self.subTest(session):
                self.assert_reported(self.run_hook(BLOCK, session=session), "保存できません")
        self.assertFalse(self.root.exists())

    def test_保存できない図があってもほかの図のリンクは出す(self):
        blocks = [f"```mermaid\npie\ntitle {number}\n```\n" for number in range(3)]
        ((url, _),) = self.links(self.run_hook(blocks[1]))
        saved = self.root / SESSION / url.rsplit("/", 1)[1]
        saved.unlink()
        saved.mkdir()
        first, third, failure = self.run_hook("".join(blocks)).split("\n")
        self.assertEqual(
            [text for _, text in self.links(f"{first}\n{third}")],
            ["📊 図1を開く（Ctrl+クリック） pie", "📊 図3を開く（Ctrl+クリック） pie"],
        )
        self.assert_reported(failure, "図2 を ~/.cache/mermaidpeek に保存できません")

    def test_置き場を作れないときは理由を画面に出す(self):
        self.root.parent.mkdir()
        self.root.write_text("ディレクトリではない")
        self.assert_reported(self.run_hook(BLOCK), "保存できません")


class UntrustedStoreTest(IntegrationTestCase):
    def setUp(self):
        super().setUp()
        self.outside = self.work / "outside"
        self.outside.mkdir()

    def test_置き場がsymlinkならリンク先に書き込まず理由を画面に出す(self):
        self.root.parent.mkdir()
        self.root.symlink_to(self.outside)
        self.assertIn("保存できません", self.run_hook(BLOCK))
        self.assertEqual(list(self.outside.iterdir()), [])

    def test_セッションのディレクトリがsymlinkならリンク先に書き込まず理由を画面に出す(self):
        self.root.mkdir(parents=True)
        (self.root / SESSION).symlink_to(self.outside)
        self.assertIn("保存できません", self.run_hook(BLOCK))
        self.assertEqual(list(self.outside.iterdir()), [])

    def test_保存ファイルの場所がsymlinkならリンク先を変えずに図のファイルへ置き換える(self):
        ((url, _),) = self.links(self.run_hook(BLOCK))
        (file,) = (self.root / SESSION).iterdir()
        file.unlink()
        target = self.outside / "target"
        target.write_text("元の中身")
        file.symlink_to(target)
        self.run_hook(BLOCK)
        self.assertEqual(target.read_text(), "元の中身")
        self.assertFalse(file.is_symlink())
        self.assert_opens(url, BLOCK)

    def test_持ち主が違うディレクトリには書き込まず理由を画面に出す(self):
        (self.root / SESSION).mkdir(parents=True)
        for path in [self.root, self.root / SESSION]:
            with self.subTest(path.name):
                message = self.run_hook(
                    BLOCK,
                    launcher=FOREIGN_OWNER_LAUNCHER,
                    variables={"FOREIGN_INODE": str(path.stat().st_ino)},
                )
                self.assertIn("持ち主が違います", message)
        self.assertEqual(list((self.root / SESSION).iterdir()), [])

    def test_dot_cacheがsymlinkならその先に保存して開ける(self):
        (self.home / ".cache").symlink_to(self.outside)
        ((url, _),) = self.links(self.run_hook(BLOCK))
        self.assertTrue((self.outside / "mermaidpeek" / SESSION).is_dir())
        self.assert_opens(url, BLOCK)
