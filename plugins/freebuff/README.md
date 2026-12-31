# Petrunner and Freebuff

This works on Linux, Windows and the Mac. Only `petrunner mic freebuff` is for
Linux alone.

Freebuff has no plugins, so nothing is installed into it. The `petrunner`
program follows it from outside, in two ways that do not depend on each other:

- **Freebuff Desktop**: two of your own hooks tell her that a terminal command
  started or ended.
- **Freebuff in a terminal**: she reads your newest chat file, if you turn that
  on.

With both at work, an open turn in the terminal stays on show. Desktop commands
show while no terminal turn is open.

**Petrunner cannot put words into Freebuff herself.** What you say to her
is not sent to Freebuff. In Desktop `talk` presses Freebuff's own
microphone button: see
[Freebuff's microphone](../../README.md#freebuffs-microphone). In a terminal,
type it yourself.

## Before you start

The program has one place, the same for every harness:
`~/.local/share/petrunner/local/petrunner` for your own build, else
`~/.local/share/petrunner/<version>/petrunner` for a downloaded one. To link your
own build (see the project's README):

    mkdir -p ~/.local/share/petrunner/local
    ln -s "$PWD/target/release/petrunner" ~/.local/share/petrunner/local/petrunner

Link it once, for all harnesses. With `XDG_DATA_HOME` set to a full path, both
are under it instead of `~/.local/share`. Below, `petrunner` means this
program.

On a Mac the downloaded one is
`~/.local/share/petrunner/<version>/Petrunner.app/Contents/MacOS/petrunner`. On
Windows the two are `%LOCALAPPDATA%\petrunner\local\petrunner.exe` and
`%LOCALAPPDATA%\petrunner\<version>\petrunner.exe`. There `~` below is
`%USERPROFILE%`.

Start her: `petrunner`. She has to be running. Nothing here starts her, so that
no window appears out of a hook or a chat by surprise. While she is not running,
nothing happens and Freebuff goes on as ever.

When the first Freebuff sign reaches her and no other harness is connected, she
listens to Freebuff. Otherwise pick it in her settings window, or with
`petrunner connect freebuff`. After ten quiet minutes she lets Freebuff go.

## Her voices

Load them once in a terminal, with `~/.local/share/petrunner/0.2.1/get-voices.sh`
for a downloaded release, or `get-voices.sh` at the top of the project for your
own build. It says what it loads and asks; `voice4` at the end adds Voice 4. See
[Her voice](../../README.md#her-voice). Then `petrunner voice on`, or her
settings window.

## Freebuff Desktop

1. In her settings window: **Setup**, **Your agent**, **Add Desktop hooks**. Or
   `petrunner freebuff add-hooks`.
2. In Freebuff Desktop open **Settings > Hooks** and turn on the two new hooks,
   one before and one after a terminal command. Freebuff runs neither until you
   do.
3. Ask Freebuff to run a command in a folder on this computer.

The command adds one `Bash` hook to `PreToolUse` and one to `PostToolUse` in
`~/.agents/hooks.json`. Your other hooks stay. The file as it was is kept
beside it as `hooks.json.petrunner-<number>.bak`. A file that is a link, is not
valid JSON or is over 1 MiB is left alone.

Each hook is one line of bash with a timeout of 5 seconds. It runs
`local/petrunner` if that is there, else the one with the highest version (on
Windows and the Mac the newest one), and ends in `hook freebuff >/dev/null 2>&1 || true`. The line holds no version, so
an update of the program changes no hook and you need not turn them on again.
The program gives up after 35 ms, prints nothing and always exits with 0, so a
command is never blocked, also when the program is gone. On Windows Freebuff
runs hooks with Git Bash; without Git for Windows it runs none.

**What leaves Freebuff:** the word `run` or `idle`, and the last part of the
folder's name. Freebuff hands a hook the command and its output; the program
reads which of the two hooks it is, the tool's name and the folder, and drops
the rest.

Limits:

- Only terminal commands. No thinking, no answer text, no "done" for a whole
  turn: hooks are not told when a turn ends.
- A command that fails looks like any other. So she is not sorry for a search
  that found nothing.
- If the second hook does not run for a command, for example because you stop
  the turn or another hook of yours blocks the command, she stays busy until the
  next one, at most ten minutes.

## Freebuff in a terminal

    petrunner freebuff on
    petrunner freebuff status
    petrunner freebuff off

**That file holds your whole chat**, so this is off until you say `on`. It is
`~/.config/manicode/projects/<folder>/chats/<time>/chat-messages.json`. If you
set `FREEBUFF_CONFIG_DIR`, have it set when you say `on`; the folder is noted
then.

While on and she is running, the names, times and sizes of your chat files are
looked at every few seconds, also while she listens to another harness. She
opens the newest one only while she listens to Freebuff, and `status` opens it to
tell you whether it is understood. It is never changed, copied or logged.

**What leaves the file:** the project folder's name, whether the agent thinks,
reads, writes, runs, waits for your answer, is done or has failed, and the
final answer only while [her voice](../../README.md#her-voice) asks for text:
while it is on and she is not hidden.

Limits:

- Late. Freebuff saves the file every few seconds between steps, so a long step
  shows nothing new until it ends, and a question of the agent may not be there
  while it waits.
- After her start, and after `on`, a chat is noticed when it is next saved.
- If Freebuff is closed or killed in the middle of a turn, she stays busy for up
  to ten minutes.
- The file's format is Freebuff's own and may change. Then she shows nothing,
  and `petrunner freebuff status` says so. The same for a file over 16 MiB.
- Symbolic links inside `projects` are not followed.
- With several chats at work, she follows the one saved last. At most 20,000
  chats are looked at; with more, the newest may be missed.

## Remove

    petrunner freebuff remove-hooks
    petrunner freebuff off

Do this before you delete the program. `remove-hooks` takes out only the two
hooks above. Afterwards check in Settings > Hooks that your own hooks are still
turned on. Delete the `.bak` files when you do not need them.

## Check

    check/freebuff.sh
