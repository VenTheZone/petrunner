# How to use Petrunner

From nothing to a character who talks with you about your code. Each step works
without the ones after it.

You need a PC with Linux (x86-64), a Wayland desktop such as Hyprland, Sway, KDE,
niri or COSMIC, and a graphics card. GNOME and X11 do not work yet. On NixOS
[build her yourself](../README.md#build-and-start) and go on with step 2.

## 1. Get her

**With Claude Code**, type this at its prompt in a terminal:

    /plugin install petrunner --marketplace VenTheZone/petrunner

Then type `/petrunner` and pick **Download**. She appears on your desktop.

**With anything else**, or to try her alone, paste this into a terminal:

    mkdir -p ~/.local/share/petrunner/0.1.0 && cd ~/.local/share/petrunner/0.1.0
    curl -fLO https://github.com/VenTheZone/petrunner/releases/download/v0.1.0/petrunner-0.1.0-x86_64-linux.tar.gz
    sha256sum petrunner-0.1.0-x86_64-linux.tar.gz
    tar -xzf petrunner-0.1.0-x86_64-linux.tar.gz && rm petrunner-0.1.0-x86_64-linux.tar.gz
    ./petrunner

The third line prints a sum. Compare it with the one on the
[release page](https://github.com/VenTheZone/petrunner/releases).

If she does not appear, look at [the packages she needs](../README.md#download).

So that the word `petrunner` works in every terminal, whichever way you got her:

    mkdir -p ~/.local/bin
    ln -s ~/.local/share/petrunner/0.1.0/petrunner ~/.local/bin/petrunner

If the terminal then does not know the word, `~/.local/bin` is not on your
`PATH`; most distributions add it when you log in again.

## 2. Put her where you like

- Drag her with the mouse, also onto another monitor.
- Right-click her for the menu: figure, hide, settings, quit.
- `petrunner settings` opens her window, with her size, how see-through she is
  and which monitor she is on.
- `petrunner figure chibi` makes her small and round. She can then stand
  anywhere, and not only on the lower edge. `petrunner figure puppet` is the way
  back.

## 3. Connect her to your coding agent

| You use | Do this |
|---|---|
| Claude Code in a terminal | Nothing more. Each new session connects by itself. |
| OpenCode 2 | Copy one file, see [its page](../plugins/opencode/README.md#install). |
| Pi | Copy one file, see [its page](../plugins/pi/README.md#install). |
| Freebuff | One command, see [its page](../plugins/freebuff/README.md#freebuff-desktop). |

Now give your agent something to do and watch her. She thinks, reads, types and
runs along. When it waits for your approval she says so. When it is done she
cheers.

She follows one harness at a time. With several open, pick one under
**Connections** in her settings window.

## 4. Give her a voice

Load her voices once. The script says what it loads, how large it is and under
which licence, and asks first:

    ~/.local/share/petrunner/0.1.0/get-voices.sh voice4

That is about 1.5 GB to download. Voice 4 is her main voice and needs a graphics
card with Vulkan and about 1 GB of its memory. Without `voice4` at the end you get the smaller
voice Light, about 0.6 GB, which needs no graphics card.

    petrunner voice on

She now reads the end of each task aloud, a few sentences at most. The very first
line can take 25 seconds. `petrunner quiet`, or Quiet in her menu, stops her in
the middle of a word.

She hides things that look like passwords and keys, but cannot know them all.
Switch the voice off where that matters.

## 5. Talk to her

    petrunner listen on

Hold the microphone sign beside her with the mouse, speak, and let go. Your words
go to the agent she follows. The microphone is open only while you hold.

To hold a key instead, in Hyprland:

    bind = SUPER, M, exec, petrunner talk
    bindr = SUPER, M, exec, petrunner talk end

You can never approve anything by voice. That always happens on your screen.

## When something is wrong

| What you see | What helps |
|---|---|
| She does not appear | Start `petrunner` in a terminal and read what it says. GNOME and X11 are not supported yet. |
| She stands still while the agent works | Start a new session of the agent. Look under **Connections** whether another one is picked. |
| "My voice files are missing" | Do step 4. |
| She speaks with another voice than before | Voice 4 found no room on the graphics card, so Light spoke. Close a game or another AI program. |
| She heard you, but the agent did not get it | The words stay in her bubble with **Copy**. |

## Take her away

If you use Freebuff, first run `petrunner freebuff remove-hooks`. Then:

    petrunner quit
    rm -r ~/.local/share/petrunner ~/.config/petrunner ~/.local/bin/petrunner

In Claude Code also `/plugin uninstall petrunner`. Her voices lie in
`~/.local/share/netrunner`, in the folders `speech` and `voice4`. Netrunner uses
the same ones, so delete them only if you do not have it.
