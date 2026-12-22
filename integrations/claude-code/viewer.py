"""mermaidpeek の起動。フックとプラグインで、パスの扱いと失敗の伝え方をそろえる。"""
import os
import subprocess
import unicodedata


class ViewerError(Exception):
    """図のリンクを作れない・開けない理由。利用者にそのまま見せる。"""


def run(path, arguments, **options):
    """mermaidpeek を起動して終わるのを待つ。`options` は subprocess.run に渡す。"""
    # 絶対パスでない名前を subprocess に渡すと、PATH や今のディレクトリから探してしまう。
    if not isinstance(path, str) or not os.path.isabs(path):
        raise ViewerError(f"mermaidpeek の場所が絶対パスではありません: {path}")
    try:
        return subprocess.run([path, *arguments], capture_output=True, **options)
    except subprocess.TimeoutExpired as error:
        raise ViewerError(f"mermaidpeek が {error.timeout} 秒たっても終わりません") from error
    except (OSError, ValueError) as error:
        raise ViewerError(f"mermaidpeek を起動できません: {path}（{error}）") from error


def require_success(result):
    if result.returncode != 0:
        lines = result.stderr.decode("utf-8", "replace").strip().split("\n")
        raise ViewerError(f"mermaidpeek が失敗しました（終了コード {result.returncode}）: {lines[0]}")


def single_line(text):
    """端末に出しても、エスケープや改行として働かない文字列にする。"""
    return "".join(c for c in text if unicodedata.category(c) not in ("Cc", "Cf", "Zl", "Zp"))
