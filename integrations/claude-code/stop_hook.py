"""Claude Code の Stop フック。返答の Mermaid の図を保存し、herdr で開けるリンクを画面に出す。

    /usr/bin/python3 -E stop_hook.py --mermaidpeek <絶対パス>
"""
import json
import os
import re
import sys
import time

import diagram_store
import viewer

# Claude Code は、これより長い systemMessage を短いプレビューに置き換え、収まるはずのリンクまで消す。
MESSAGE_LIMIT = 10_000
LIST_ROW = re.compile(r"(\d+)\t(\d+)-(\d+)\t(.*)")


def main():
    if os.environ.get("HERDR_ENV") != "1":
        return
    # 所有者の権限まで削る umask だと、作ったディレクトリを自分で開けない。
    os.umask(0o077)
    event = json.load(sys.stdin.buffer)
    reply = (event.get("last_assistant_message") or "").encode("utf-8", "replace")
    # 図の書き方の規則はここに書かない。mermaidpeek の規則とずれると、図があるのにリンクが出なくなる。
    if b"mermaid" not in reply.lower():
        return
    try:
        message = report(event["session_id"], reply)
    except viewer.ViewerError as error:
        message = f"mermaidpeek: 図のリンクを作れません。{viewer.single_line(str(error))}"
    if message:
        print(json.dumps({"systemMessage": message}))


def report(session_id, reply):
    lines = reply.split(b"\n")
    links = []
    failures = []
    for index, start, end, summary in list_diagrams(reply):
        block = b"\n".join(lines[start - 1 : end]) + b"\n"
        try:
            ref = diagram_store.save(session_id, block)
        except (OSError, ValueError) as error:
            failures.append(f"図{index} を ~/.cache/mermaidpeek に保存できません: {error}")
            continue
        # Claude Code はフックの出力を灰色で出し、リンクに下線も付けない。色の付く絵文字と操作の説明で気づけるようにする。
        label = f"📊 図{index}を開く（Ctrl+クリック） {summary}"
        links.append(hyperlink(ref.url(), viewer.single_line(label)))
    if links:
        try:
            diagram_store.prune(time.time())
        except OSError as error:
            failures.append(f"古い図を消せません: {error}")
    return fit_links(links, [f"mermaidpeek: {viewer.single_line(line)}" for line in failures])


def fit_links(links, notes):
    """リンクと伝言を 1 つの文字列にする。上限を超えるなら、後ろのリンクを省いて、省いた数を伝える。"""
    message = "\n".join(links + notes)
    if message_length(message) <= MESSAGE_LIMIT:
        return message
    room = MESSAGE_LIMIT - message_length("\n".join([omission(len(links)), *notes]))
    shown = []
    for link in links:
        room -= message_length(link) + len("\n")
        if room < 0:
            break
        shown.append(link)
    return "\n".join([*shown, omission(len(links) - len(shown)), *notes])


def omission(count):
    return f"mermaidpeek: 表示できる量を超えるので、残り {count} 個の図のリンクを省きました"


def message_length(text):
    # Claude Code は JavaScript で動くので、絵文字は 2 文字に数えられる。
    return len(text.encode("utf-16-le")) // 2


def list_diagrams(reply):
    """`mermaidpeek --list` が返す図の（番号, 開始行, 終了行, 説明）。"""
    result = viewer.run(
        mermaidpeek_path(), ["--format", "markdown", "--list", "-"], input=reply, timeout=5
    )
    # 終了コードでは見分けられない。図が無いときの 2 は、引数の誤りにも使われる。
    if b"no Mermaid diagram found" in result.stderr:
        return []
    viewer.require_success(result)
    rows = result.stdout.decode("utf-8", "replace").rstrip("\n").split("\n")
    return [parse_row(row) for row in rows]


def parse_row(row):
    match = LIST_ROW.fullmatch(row)
    if not match:
        raise viewer.ViewerError(f"mermaidpeek の図の一覧を読めません: {row}")
    index, start, end, summary = match.groups()
    return int(index), int(start), int(end), summary


def mermaidpeek_path():
    # argparse は使わない。引数の誤りを終了コード 2 で伝えるので、Stop フックでは Claude が止まれなくなる。
    if len(sys.argv) != 3 or sys.argv[1] != "--mermaidpeek":
        raise viewer.ViewerError("フックのコマンドに --mermaidpeek <絶対パス> を指定してください")
    return sys.argv[2]


def hyperlink(url, text):
    return f"\x1b]8;;{url}\x1b\\{text}\x1b]8;;\x1b\\"


if __name__ == "__main__":
    main()
