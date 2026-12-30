# Petrunner for Pi

A small extension that tells Petrunner, the character on your desktop, what Pi
is doing. She thinks, reads, types and runs along, says when a dialog of Pi
waits for you, and cheers or is sorry at the end of a turn.

For Pi (`@earendil-works/pi-coding-agent`) 1.12.0, tried with that version.

## Install

From a copy of the project:

    pi install /path/to/petrunner/plugins/pi

Pi loads it from that folder, so leave the folder where it is. Or copy the one
file, and the copy of the project is not needed any more:

    mkdir -p ~/.pi/agent/extensions/petrunner
    cp plugins/pi/index.ts ~/.pi/agent/extensions/petrunner/

Use one of the two, not both. Start Pi again.

The extension does not download the program. It looks for her here, and does
nothing while she is in neither place:

1. `~/.local/share/petrunner/local/petrunner`, your own build (see the
   project's README):

        mkdir -p ~/.local/share/petrunner/local
        ln -s "$PWD/target/release/petrunner" ~/.local/share/petrunner/local/petrunner

2. `~/.local/share/petrunner/0.3.0/petrunner`, a downloaded release.

On Windows copy the file into `%USERPROFILE%\.pi\agent\extensions\petrunner\`, and
she is looked for in `%LOCALAPPDATA%\petrunner\local\` and then
`%LOCALAPPDATA%\petrunner\0.3.0\`.

Link your build once, for all harnesses. With `XDG_DATA_HOME` set to a full
path, both are under it instead of `~/.local/share`.

She connects when a session starts. If you quit her, Pi works on as before, and
she stays away until a new session.

`pi -p`, `pi --mode json` and the SDK connect to nothing, so helpers that are
started that way stay silent. So does Pi in RPC mode when anything that a Pi
started runs it: another Pi, or an editor opened from one.

## Her voices

Load them once in a terminal, with `~/.local/share/petrunner/0.3.0/get-voices.sh`
for a downloaded release, or `get-voices.sh` at the top of the project for your
own build. It says what it loads and asks; `voice4` at the end adds Voice 4. See
[Her voice](../../README.md#her-voice). Then `petrunner voice on`, or her
settings window.

## What leaves Pi

It goes to a child process, `petrunner link pi`, and from there over a private
socket to her, on this PC only:

- the last part of the project folder's name, and the session's id;
- that you sent a prompt, never its words;
- one word of state: `think`, `read`, `write`, `run`, `wait`, `done`, `failed`
  or `idle`;
- the final answer, at most 8,000 characters, only while she asks for it: while
  her voice is on and she is not hidden. See
  [Her voice](../../README.md#her-voice).

Prompts, commands, output, file names, thoughts, tool names and what a tool or
helper returns never go to her. The child starts with an emptied environment
that keeps only what her window, sound and language need, so no API key reaches
it.

## Approvals

Pi asks for no approval of its own. `wait` shows while a dialog of an extension,
such as a permission gate, is open during a turn.

## What she can do

She can send a prompt into the session, at most 4,000 characters. While the
agent works, it steers the running turn. It is sent as plain text: Pi runs no
`/` command from it. It is refused while a dialog is open, and while Pi
compacts because you typed `/compact`. She has no way to answer a dialog. She
sends what you [say to her](../../README.md#talking-to-her).

## Remove

    pi remove /path/to/petrunner/plugins/pi

or `rm -r ~/.pi/agent/extensions/petrunner`. Then, if no other harness uses her,
delete the program and her settings. For Freebuff first run
`petrunner freebuff remove-hooks`.

    rm -rf ~/.local/share/petrunner ~/.config/petrunner

## Test

    node --test plugins/pi/petrunner.test.ts

With Node 24 or newer, or `bun test --timeout 30000
./plugins/pi/petrunner.test.ts`. It drives the extension with made-up events and
a stand-in for the child; Pi is not needed.
