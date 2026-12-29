# Petrunner for Claude Code

A small mod that tells Petrunner, the character on your desktop, what Claude
Code is doing. She thinks, reads, types and runs along, says when an approval
waits for you, and cheers or is sorry at the end of a turn.

It needs Claude Code 2.1.336 or newer and a Linux Wayland desktop, a Mac with an
Apple chip or Windows 11 (see the project's README). Where your organisation
turns mods off, she cannot connect.

It works in Claude Code in a terminal only. The Claude Desktop app and VS Code
do not connect today, and `/petrunner` is not there.

## Install

At the prompt of a terminal session:

    /plugin install petrunner --marketplace VenTheZone/petrunner

From a copy of the project, for one session and without installing:

    claude --plugin-dir /path/to/petrunner/plugins/claude

## Get her

Type `/petrunner`. If the program is not on your PC, it names the version, size,
address and licences and asks. Only after you pick **Download** does `get.sh`
load the archive, compare its SHA-256 with the one written in `get.sh`, and
unpack it into `~/.local/share/petrunner/<version>/`. A wrong or cut download is
deleted and nothing is installed.

On a Mac with an Apple chip it is the zip with `Petrunner.app`, unpacked into the
same folder. A build of your own is linked into place as on Linux. There is
nothing to load for an Intel Mac.

On Windows `get.ps1` does the same with Windows PowerShell, into
`%LOCALAPPDATA%\petrunner\<version>\`. A build of your own goes into
`%LOCALAPPDATA%\petrunner\local\`. Her voices: double-click `get-voices.cmd` in
her folder.

On NixOS the download would not start, so there `get.sh` loads nothing. There, or
wherever you want your own build, build her (see the project's README) and link
your build into place:

    mkdir -p ~/.local/share/petrunner/local
    ln -s "$PWD/target/release/petrunner" ~/.local/share/petrunner/local/petrunner

Link it once, for all harnesses. A program there is used first and nothing is
downloaded. With `XDG_DATA_HOME` set to a full path, both folders are under it
instead of `~/.local/share`.

`get.sh` gets no proxy settings, so behind a proxy the download fails. Put the
program in place by hand as above.

Once the program is there, each new session in a terminal connects by itself.
`/petrunner` brings her back after you hid her or quit her. If you quit her,
Claude Code works on as before, and she stays away until a new session or
`/petrunner`.

After an update of the plugin to a newer program version, type `/petrunner` once
to download it. Old version folders stay until you delete them.

`claude -p` and the Agent SDK connect to nothing. So does a session where the
program is not installed.

## Her voices

After `/petrunner` has downloaded her, load them once in a terminal:

    ~/.local/share/petrunner/0.2.0/get-voices.sh

With `voice4` at the end it loads Voice 4 too. With a build of your own, run
`get-voices.sh` at the top of the project. It says what it loads and asks; see
[Her voice](../../README.md#her-voice). Then `/petrunner`, and switch the voice
on in her settings window.

## What leaves Claude Code

It goes to a child process, `petrunner link claude`, and from there over a
private socket to her, on this PC only:

- the last part of the project folder's name (in your home folder that is
  usually your user name), and the session's id;
- that you sent a prompt, never its words;
- one word of state: `think`, `read`, `write`, `run`, `wait`, `done`, `failed`
  or `idle`;
- the final answer of the main agent, at most 8,000 characters, only while she
  asks for it: while her voice is on and she is not hidden. See
  [Her voice](../../README.md#her-voice).

Prompts, commands, output, file names, thoughts, tool names and anything of a
subagent never go to her. The child starts with an emptied environment that keeps
only what her window, sound and language need, so no API key reaches it.

## What she can do

She can send a prompt into the session, as your words, at most 4,000
characters. It is refused while an approval or question is open, and when it
starts with `/` or `!`. If Claude Code will not take it, it waits in your prompt
box. She has no way to answer an approval. She sends what you [say to her](../../README.md#talking-to-her).

One case gets past the refusal. A prompt taken a moment before an approval opens
waits in Claude Code's queue while the approval is open, and goes in as an
ordinary prompt after you have decided. It does not answer the approval, but it
is read after it. A mod cannot close this gap.

## Remove

    /plugin uninstall petrunner@petrunner

Then, if no other harness uses her, delete the program and her settings. For
Freebuff first run `petrunner freebuff remove-hooks`.

    rm -rf ~/.local/share/petrunner ~/.config/petrunner

## For who publishes a release

`check/release.sh` makes the Linux archives and prints their sizes and SHA-256; the
workflows make the Windows and Mac zips and their sums. Set `version`, `url`,
`sha256` and `size` at the top of `get.sh` and of `get.ps1`, and `mac_url`,
`mac_sha256` and `mac_size` in `get.sh`. The Linux archive is a
`.tar.gz` with `petrunner`, `petrunner-window` and `nr-voice` at its top. While `sha256`
is empty, nothing is downloaded. `voice4_sha` and `voice4_mb` of
`get-voices.sh` are for the archive of Voice 4, which goes to the same release.

## Tests

    claude plugin test plugins/claude
    powershell -NoProfile -File check/scripts.test.ps1
    plugins/claude/get.test.sh
    ./get-voices.test.sh
    plugins/claude/live.test.py

The first runs the mod inside Claude Code's test kit with a stand-in for the
child. The second needs `curl` and `python3`, serves a made-up archive on
127.0.0.1 and installs into a folder of its own. The third needs `claude`,
`python3` and `git`. It runs real Claude Code sessions with a home of their own,
a made-up model on 127.0.0.1 and a stand-in for the child, and checks what the
test kit cannot: a refused approval, a question, a plan approval, tools side by
side and a prompt into a running turn. It uses no login and no real model.
