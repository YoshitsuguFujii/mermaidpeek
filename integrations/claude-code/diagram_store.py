"""Claude Code の返答から取り出した図の置き場（~/.cache/mermaidpeek/<セッションID>/<ハッシュ>.md）と、図を指す URL。

置き場のパスは一度に開かず、mermaidpeek から先をディレクトリの fd で 1 段ずつ開いて確かめる。
パスで確かめてからパスで開くと、その間に symlink へ差し替えられる。
"""
import contextlib
import fcntl
import hashlib
import os
import re
import secrets
import stat
from dataclasses import dataclass
from pathlib import Path

RETENTION_DAYS = 14

# 9 番（discard）は通常どのサービスも待ち受けない。プラグインが無くてブラウザーで開かれても、外部へは通信しない。
_URL_PREFIX = "http://127.0.0.1:9/mermaidpeek/"
_SESSION_ID = re.compile(r"[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}")
_NAME = re.compile(r"[0-9a-f]{32}\.md")
_TEMPORARY_NAME = re.compile(rf"\.{_NAME.pattern}\.[0-9a-f]{{16}}")


@dataclass(frozen=True)
class DiagramRef:
    """保存した図 1 つの場所。決まった形のものしか作れないので、置き場の外は指せない。"""

    session_id: str
    name: str

    def __post_init__(self):
        if not _SESSION_ID.fullmatch(self.session_id) or not _NAME.fullmatch(self.name):
            raise ValueError("図の場所の形が違います")

    @classmethod
    def parse(cls, url):
        """`url()` が作る形の URL だけを受け付け、ほかは ValueError にする。"""
        if not url.startswith(_URL_PREFIX):
            raise ValueError("図の URL ではありません")
        session_id, _, name = url[len(_URL_PREFIX) :].partition("/")
        return cls(session_id, name)

    def url(self):
        return f"{_URL_PREFIX}{self.session_id}/{self.name}"


def save(session_id, block):
    """図のコードブロック（bytes）を保存する。同じセッションの同じ図は、いつも同じ場所になる。"""
    ref = DiagramRef(session_id, hashlib.sha256(block).hexdigest()[:32] + ".md")
    # 掃除と重なると、確かめた直後のディレクトリや、保存し直した図を消されることがある。
    with _root(create=True) as root, _locked(root, fcntl.LOCK_SH):
        with _directory(ref.session_id, root, create=True) as session:
            _write_atomically(session, ref.name, block)
    return ref


def open_diagram(ref):
    """保存した図を読み取り用に開き、fd を返す。閉じるのは呼び出し側。"""
    with _root(create=False) as root, _directory(ref.session_id, root, create=False) as session:
        # O_NONBLOCK が無いと、名前付きパイプを置かれたときに開くところで止まる。
        fd = os.open(ref.name, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=session)
    try:
        status = os.fstat(fd)
        if not stat.S_ISREG(status.st_mode):
            raise PermissionError(f"通常のファイルではありません: {ref.name}")
        _require_own(status, ref.name)
    except BaseException:
        os.close(fd)
        raise
    return fd


def prune(now):
    """`now`（UNIX 時刻）の時点で保存期間を過ぎた図と、空のディレクトリを消す。

    ほかのプロセスが置き場を使っている間は何もしない。待つと、リンクの表示まで止まる。
    """
    expiry = now - RETENTION_DAYS * 24 * 60 * 60
    errors = []
    with _root(create=False) as root:
        try:
            with _locked(root, fcntl.LOCK_EX | fcntl.LOCK_NB):
                for session_id in os.listdir(root):
                    try:
                        _prune_session(session_id, root, expiry)
                    except OSError as error:
                        errors.append(error)
        except BlockingIOError:
            return
    if errors:
        raise errors[0]


def _prune_session(session_id, root, expiry):
    if not _SESSION_ID.fullmatch(session_id) or not stat.S_ISDIR(_lstat(session_id, root).st_mode):
        return
    with _directory(session_id, root, create=False) as session:
        for name in os.listdir(session):
            if not _NAME.fullmatch(name) and not _TEMPORARY_NAME.fullmatch(name):
                continue
            status = _lstat(name, session)
            if stat.S_ISREG(status.st_mode) and status.st_mtime < expiry:
                os.unlink(name, dir_fd=session)
        empty = not os.listdir(session)
    if empty:
        os.rmdir(session_id, dir_fd=root)


@contextlib.contextmanager
def _root(create):
    cache = Path.home() / ".cache"
    if create:
        cache.mkdir(mode=0o700, parents=True, exist_ok=True)
    # ~/.cache は別のディスクへの symlink にしている人がいるので、ここだけは symlink をたどる。
    cache_fd = os.open(cache, os.O_RDONLY | os.O_DIRECTORY)
    try:
        with _directory("mermaidpeek", cache_fd, create) as root:
            yield root
    finally:
        os.close(cache_fd)


@contextlib.contextmanager
def _directory(name, parent, create):
    if create:
        with contextlib.suppress(FileExistsError):
            os.mkdir(name, 0o700, dir_fd=parent)
    fd = os.open(name, os.O_RDONLY | os.O_NOFOLLOW | os.O_DIRECTORY, dir_fd=parent)
    try:
        _require_own(os.fstat(fd), name)
        if create:
            os.fchmod(fd, 0o700)
        yield fd
    finally:
        os.close(fd)


@contextlib.contextmanager
def _locked(fd, operation):
    fcntl.flock(fd, operation)
    try:
        yield
    finally:
        fcntl.flock(fd, fcntl.LOCK_UN)


def _write_atomically(directory, name, content):
    temporary = f".{name}.{secrets.token_hex(8)}"
    fd = os.open(
        temporary, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600, dir_fd=directory
    )
    try:
        with open(fd, "wb") as file:
            os.fchmod(fd, 0o600)
            file.write(content)
        os.replace(temporary, name, src_dir_fd=directory, dst_dir_fd=directory)
    except BaseException:
        os.unlink(temporary, dir_fd=directory)
        raise


def _lstat(name, directory):
    return os.stat(name, dir_fd=directory, follow_symlinks=False)


def _require_own(status, name):
    if status.st_uid != os.geteuid():
        raise PermissionError(f"持ち主が違います: {name}")
