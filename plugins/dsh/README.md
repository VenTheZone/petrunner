# Petrunner for DeepSeek Harness

A small plugin that tells Petrunner, the character on your desktop, what
DeepSeek Harness (`dsh`) is doing. She thinks, reads, types and runs along, says
when an approval or a question waits for you, and cheers or is sorry at the end
of a turn.

For `@deepseek-ai/dsh` 0.4.0-rc.2, tried with that version. DeepSeek Harness is a
developer preview and says itself that updates will break things. If she stays
still after an update, this plugin needs one too.

## Install

In her settings window: **Setup**, **Your agent**, **Install for DeepSeek
Harness**. Then start `dsh` again.

By hand, from a copy of the project:

    mkdir -p ~/.dsh/petrunner
    cp plugins/dsh/petrunner.mjs ~/.dsh/petrunner/

and add this to the list in `~/.dsh/cordis.patch.yml`, or make the file with it:

    - insert:
        - id: petrunner
          name: ./petrunner/petrunner.mjs

With `DSH_HOME` set, use that folder instead of `~/.dsh`. On Windows `~` is
`%USERPROFILE%`.

The button does the same. It never replaces a plugin file that differs, and it
only adds to the end of `cordis.patch.yml`. Where that is not safe it leaves the
file as it is and shows the row for you to add.

The plugin does not download the program. It looks for her here, and does
nothing while she is in neither place:

1. `~/.local/share/petrunner/local/petrunner`, your own build (see the
   project's README):

        mkdir -p ~/.local/share/petrunner/local
        ln -s "$PWD/target/release/petrunner" ~/.local/share/petrunner/local/petrunner

2. `~/.local/share/petrunner/0.2.1/petrunner`, a downloaded release.

On Windows these are `%LOCALAPPDATA%\petrunner\local\` and
`%LOCALAPPDATA%\petrunner\0.2.1\`. With `XDG_DATA_HOME` set to a full path, both
are under it instead of `~/.local/share`.

## Which sessions

The row holds for every profile: `dsh web`, `dsh acp` for editors, and your own.
The profiles that programs start, `headless`, `sdk`, `sdk-preset`, `sdk-minimal`
and `cua-mcp`, connect to nothing.

She connects when a session is opened. All sessions of one `dsh` share one link.
After ten minutes with nothing going on it ends, and the next thing that happens
starts it again. If you quit her, `dsh` works on as before, and she stays away
until a session is opened.

## What leaves DeepSeek Harness

It goes to a child process, `petrunner link dsh`, and from there over a private
socket to her, on this PC only:

- the last part of the project folder's name, and the session's id;
- that you sent a prompt, never its words;
- one word of state: `think`, `read`, `write`, `run`, `wait`, `done`, `failed`
  or `idle`;
- the final answer of the main agent, at most 8,000 characters, only while she
  asks for it: while her voice is on and she is not hidden. See
  [Her voice](../../README.md#her-voice).

Prompts, commands, output, file names, thoughts, tool names and what a subagent
says never go to her. An approval of a subagent shows as `wait` of the session
that started it, because it waits for you. The child starts with an emptied
environment that keeps only what her window, sound and language need, so no API
key reaches it.

## What she can do

She can send a prompt into a session, at most 4,000 characters. While the agent
works, it steers the running turn. It is refused while an approval or question is
open. She has no way to answer either. She sends what you
[say to her](../../README.md#talking-to-her).

## Remove

Take the row out of `~/.dsh/cordis.patch.yml`, then `rm -r ~/.dsh/petrunner`.

## Test

    node --test plugins/dsh/petrunner.test.ts

With Node 24 or newer, or `bun test --timeout 30000
./plugins/dsh/petrunner.test.ts`. It drives the plugin with made-up events and a
stand-in for the child; DeepSeek Harness is not needed.
