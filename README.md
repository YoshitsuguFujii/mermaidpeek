# mermaidpeek

[日本語はこちら](README_jp.md)

`mermaidpeek` is a macOS viewer that opens Mermaid diagrams straight from the terminal.
It is built to be used from AI tools such as Claude Code, so you can look at a diagram as soon as it appears in a reply.

It renders with [merman](https://github.com/Latias94/merman), a Mermaid implementation in Rust. It needs no browser and no network connection.

## Install

On a Mac with Apple silicon, run the following command. Run it again to update.

```sh
curl -fsSL https://github.com/YoshitsuguFujii/mermaidpeek/releases/latest/download/install.sh | bash
```

It installs `~/Applications/mermaidpeek.app` and the scripts for the [Claude Code and herdr integration](#use-with-claude-code-and-herdr).

To run it as the `mermaidpeek` command, add this line to `~/.zshrc`:

```sh
export PATH="$HOME/Applications/mermaidpeek.app/Contents/MacOS:$PATH"
```

On an Intel Mac, build and install from a checkout of this repository. You need Rust.

```sh
scripts/package-release.sh
scripts/install.sh "target/release/mermaidpeek-macos-$(uname -m).zip"
```

The app is not notarized by Apple, so macOS may block it depending on your settings.

## Use

```sh
mermaidpeek diagram.mmd                 # open in a normal window
mermaidpeek --transient diagram.mmd     # open a popup; press ESC or click outside to close it
mermaidpeek notes.md:42                 # the diagram that contains line 42 of notes.md
mermaidpeek --index 2 notes.md          # the second diagram in notes.md
mermaidpeek --list notes.md             # list the diagrams
pbpaste | mermaidpeek                   # standard input
mermaidpeek --check notes.md:42         # check that it renders, without opening a window
```

The command does not return until you close the window. For the other options, run `mermaidpeek --help` (the help text is in Japanese).

| Input | Action |
| --- | --- |
| Cmd + + / Cmd + - / Cmd + scroll / pinch | Zoom in and out |
| Cmd + 0 | Fit to the window |
| Drag, scroll | Pan |
| Cmd + W | Close |

You can use Ctrl instead of Cmd, except for Cmd + scroll.

| Exit code | Meaning |
| --- | --- |
| 0 | Success |
| 1 | The input cannot be read, or the diagram cannot be rendered |
| 2 | Invalid arguments, no diagram found, or more than one diagram and none selected |

## Use with Claude Code and herdr

You can open diagrams directly from the replies of Claude Code running inside [herdr](https://herdr.dev).

1. When a reply contains a Mermaid diagram, a Claude Code `Stop` hook prints a link such as `📊 図1を開く（Ctrl+クリック） graph TD` ("Open diagram 1 (Ctrl+click)").
2. When you Ctrl+click the link, a herdr plugin opens the diagram as a popup.

Only diagrams in the last reply of a turn get a link.

### Set up

You need herdr 0.9.5 or later, and Xcode or the Command Line Tools.

1. With herdr running, run the [install](#install) command. It also registers the herdr plugin.
2. Add the hook settings that the installer prints at the end to `~/.claude/settings.json`. Keep the trailing `|| exit 1`. Without it, Claude Code cannot stop when the script is missing.
3. To see a notification when a diagram cannot be opened, add this to herdr's `config.toml`:

   ```toml
   [ui.toast]
   delivery = "herdr"
   ```

Diagrams are saved in `~/.cache/mermaidpeek/`. Diagrams older than 14 days are deleted the next time a diagram is saved.

### Remove the integration

1. Remove the `Stop` hook from `~/.claude/settings.json`. If you delete the scripts first, the hook fails in every session.
2. Run the following commands:

   ```sh
   rm -r "$(herdr plugin config-dir mermaidpeek.claude-code)"
   herdr plugin unlink mermaidpeek.claude-code
   rm -r ~/.local/share/mermaidpeek ~/.cache/mermaidpeek
   ```

## Develop

```sh
cargo build --release
cargo test
/usr/bin/python3 -m unittest discover -s integrations/claude-code/tests   # uses the built mermaidpeek
/usr/bin/python3 -m unittest discover -s scripts/tests
```

To release a new version, update the version in `Cargo.toml`, commit it, and push a tag for the same version (such as `v0.1.0`).
GitHub Actions creates a draft release. Check its contents, then publish it.

## License

mermaidpeek is released under the [MIT License](LICENSE). The licenses of its dependencies are listed in [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).

After you change the dependencies, regenerate that list and commit it:

```sh
cargo install cargo-about --locked --features cli
cargo fetch
scripts/third-party-licenses.sh
```
