# Petrunner for OpenCode

A small plugin that tells Petrunner, the character on your desktop, what
OpenCode is doing. She thinks, reads, types and runs along, says when an
approval or a question waits for you, and cheers or is sorry at the end of a
turn.

For **OpenCode 2**, the release you get from `opencode.ai/v2/install` or
`npm install -g @opencode/cli`. Tried with 2.6.7. It does not work with
OpenCode 1.

## Install

The plugin is one file. Copy it into OpenCode's plugin folder:

    mkdir -p ~/.config/opencode/plugins
    cp plugins/opencode/petrunner.ts ~/.config/opencode/plugins/

OpenCode picks it up by itself. It does not download the program. It looks for
her here, and does nothing while she is in neither place:

1. `~/.local/share/petrunner/local/petrunner`, your own build (see the
   project's README):

        mkdir -p ~/.local/share/petrunner/local
        ln -s "$PWD/target/release/petrunner" ~/.local/share/petrunner/local/petrunner

2. `~/.local/share/petrunner/0.2.1/petrunner`, a downloaded release.

On Windows copy the file into `%USERPROFILE%\.config\opencode\plugins\`, and she
is looked for in `%LOCALAPPDATA%\petrunner\local\` and then
`%LOCALAPPDATA%\petrunner\0.2.1\`.

Link your build once, for all harnesses. With `XDG_DATA_HOME` set to a full
path, both are under it instead of `~/.local/share`.

She connects at the first prompt of a session. If you quit her, she stays away
until a new session.

OpenCode runs plugins in its background service, not in the window you type in.
The service has to have been started from your desktop, or she has no display to
appear on. Nothing tells the plugin that a window was closed, so it closes her
connection after ten minutes in which no session of the folder did anything, and
opens it again with the next prompt; if you had picked OpenCode, she listens to
it again. The price: a window that is open but unused loses
her after about twenty minutes (those ten, and ten she waits alone), until
the next prompt. If you quit her during the last ten, the next prompt brings her
back. `opencode service stop` ends the connection at once.

`opencode run` uses the service if it is running, else a private one that ends
with the command. She shows both.

While a subagent goes on after the main agent's turn, she keeps running, and
cheers once, at the real end. `/compact` ends without a cheer.

## Her voices

Load them once in a terminal, with `~/.local/share/petrunner/0.2.1/get-voices.sh`
for a downloaded release, or `get-voices.sh` at the top of the project for your
own build. It says what it loads and asks; `voice4` at the end adds Voice 4. See
[Her voice](../../README.md#her-voice). Then `petrunner voice on`, or her
settings window.

## What leaves OpenCode

It goes to a child process, `petrunner link opencode`, one for each project
folder, and from there over a private socket to her, on this PC only:

- the last part of the project folder's name, and the session's id;
- that you sent a prompt, never its words;
- one word of state: `think`, `read`, `write`, `run`, `wait`, `done`, `failed`
  or `idle`;
- the final answer of the main agent, at most 8,000 characters, only while she
  asks for it: while her voice is on and she is not hidden. See
  [Her voice](../../README.md#her-voice).

Prompts, commands, output, file names, thoughts, tool names and what a subagent
says never go to her. An approval or question of a subagent shows as `wait` of
the session that started it, because it waits for you. The child starts with an
emptied environment that keeps only what her window, sound and language need, so
no API key reaches it.

## What she can do

She can send a prompt into a session, at most 4,000 characters. While the agent
works, it is added to the running turn. It is refused while an approval or
question is open. One that arrives a moment before an approval opens waits in
OpenCode's queue and answers nothing. She has no way to answer an approval. She
sends what you [say to her](../../README.md#talking-to-her).

## Remove

    rm ~/.config/opencode/plugins/petrunner.ts

Then, if no other harness uses her, delete the program and her settings. For
Freebuff first run `petrunner freebuff remove-hooks`.

    rm -rf ~/.local/share/petrunner ~/.config/petrunner

## Test

    node --test plugins/opencode/petrunner.test.ts

With Node 24 or newer, or `bun test --timeout 30000
./plugins/opencode/petrunner.test.ts`. It drives the plugin with made-up events
and a stand-in for the child; OpenCode is not needed.
