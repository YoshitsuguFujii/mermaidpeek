"""herdr のプラグイン。Ctrl+クリックされたリンクの図を、mermaidpeek の一時表示で開く。"""
import json
import os
import subprocess
import sys

import diagram_store
import viewer


def main():
    try:
        open_clicked_diagram()
    except viewer.ViewerError as error:
        reason = viewer.single_line(str(error))
        print(reason, file=sys.stderr)
        subprocess.run(
            [
                os.environ["HERDR_BIN_PATH"],
                "notification",
                "show",
                "mermaidpeek: 図を開けません",
                "--body",
                reason,
            ]
        )
        sys.exit(1)


def open_clicked_diagram():
    diagram_fd = open_saved_diagram(os.environ.get("HERDR_PLUGIN_CLICKED_URL", ""))
    try:
        result = viewer.run(
            mermaidpeek_path(), ["--transient", "--format", "markdown", "-"], stdin=diagram_fd
        )
    finally:
        os.close(diagram_fd)
    viewer.require_success(result)


def open_saved_diagram(url):
    try:
        return diagram_store.open_diagram(diagram_store.DiagramRef.parse(url))
    except ValueError as error:
        raise viewer.ViewerError("図のリンクの形ではありません") from error
    except FileNotFoundError as error:
        raise viewer.ViewerError(
            f"図が残っていません（保存期間は {diagram_store.RETENTION_DAYS} 日です）"
        ) from error
    except OSError as error:
        raise viewer.ViewerError(f"保存した図を読めません: {error}") from error


def mermaidpeek_path():
    path = os.path.join(os.environ["HERDR_PLUGIN_CONFIG_DIR"], "config.json")
    try:
        with open(path, encoding="utf-8") as file:
            return json.load(file)["mermaidpeek"]
    except (OSError, ValueError, KeyError, TypeError) as error:
        raise viewer.ViewerError(
            f'設定ファイルに {{"mermaidpeek": "<絶対パス>"}} を書いてください: {path}'
        ) from error


if __name__ == "__main__":
    main()
