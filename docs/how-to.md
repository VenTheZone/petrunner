# How to use Petrunner

From nothing to a character who talks with you about your code. Each step works
without the ones after it.

You need one of these:

- **Linux** on an x86-64 PC with a Wayland desktop such as Hyprland, Sway, KDE, niri or COSMIC,
  and a graphics card. GNOME and X11 do not work yet. On NixOS
  [build her yourself](../README.md#build-and-start) and go on with step 2.
- **Windows 11** on an x86-64 PC. This is a beta: GitHub's Windows machines build and try her,
  but no real graphics card, loudspeaker, microphone or second monitor has been
  tried there.
- **A Mac with an Apple chip** and macOS 14.2 or newer. This is a beta too:
  GitHub's Macs build and try her, but no real microphone, loudspeaker or second
  monitor has been tried, and no person has used her on one. There is nothing for
  Macs with an Intel chip.

## 1. Get her

**With Claude Code**, type this at its prompt in a terminal:

    /plugin install petrunner --marketplace VenTheZone/petrunner

Then type `/petrunner` and pick **Download**. She appears on your desktop.

**With anything else on Linux**, or to try her alone, paste this into a terminal:

    mkdir -p ~/.local/share/petrunner/0.2.1 && cd ~/.local/share/petrunner/0.2.1
    curl -fLO https://github.com/VenTheZone/petrunner/releases/download/v0.2.1/petrunner-0.2.1-x86_64-linux.tar.gz
    sha256sum petrunner-0.2.1-x86_64-linux.tar.gz
    tar -xzf petrunner-0.2.1-x86_64-linux.tar.gz && rm petrunner-0.2.1-x86_64-linux.tar.gz
    ./petrunner

The third line prints a sum. Compare it with the one on the
[release page](https://github.com/VenTheZone/petrunner/releases).

To have her in your app launcher, with her own icon (**Download** in Claude Code
does this for you):

    ./petrunner launcher

If she does not appear, look at [the packages she needs](../README.md#download).

So that the word `petrunner` works in every terminal, whichever way you got her:

    mkdir -p ~/.local/bin
    ln -s ~/.local/share/petrunner/0.2.1/petrunner ~/.local/bin/petrunner

If the terminal then does not know the word, `~/.local/bin` is not on your
`PATH`; most distributions add it when you log in again.

### On Windows, by hand

1. Load `petrunner-0.2.1-x86_64-windows.zip` from the
   [release page](https://github.com/VenTheZone/petrunner/releases).
2. To compare its sum with the one on that page, type this in PowerShell, in the
   folder of the download:

       Get-FileHash petrunner-0.2.1-x86_64-windows.zip

3. Right-click the zip, **Extract All**, and give
   `%LOCALAPPDATA%\petrunner\0.2.1` as the folder. The plugins look for her
   there.
4. Double-click `petrunner.exe`. She appears.

The first time, Windows may show a blue box, **Windows protected your PC**. Click
**More info**, then **Run anyway**. It comes because the program is not signed:
a signature costs money. Compare the sum first.

### On a Mac, by hand

Paste this into Terminal:

    mkdir -p ~/.local/share/petrunner/0.2.1 && cd ~/.local/share/petrunner/0.2.1
    curl -fLO https://github.com/VenTheZone/petrunner/releases/download/v0.2.1/petrunner-0.2.1-aarch64-macos.zip
    shasum -a 256 petrunner-0.2.1-aarch64-macos.zip
    ditto -x -k petrunner-0.2.1-aarch64-macos.zip . && rm petrunner-0.2.1-aarch64-macos.zip
    open Petrunner.app

The third line prints a sum. Compare it with the one on the
[release page](https://github.com/VenTheZone/petrunner/releases). The plugins
look for her in that folder. She has no icon in the Dock.

Loaded with a browser instead, macOS does not open her the first time, because
she is not notarized by Apple: that costs money. Compare the sum, try to open
her once, then go to **System Settings > Privacy & Security** and click **Open
Anyway**.

For the word `petrunner` in Terminal:

    mkdir -p ~/.local/bin
    ln -s ~/.local/share/petrunner/0.2.1/Petrunner.app/Contents/MacOS/petrunner ~/.local/bin/petrunner

macOS does not have `~/.local/bin` on its `PATH`. To add it, run
`echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.zprofile` and open a new
window.

### The first start

Her settings window opens on **Setup**, four short steps: what is there, your
agent, her voice, your microphone. They do the same as steps 3 to 5 below, with
buttons. Nothing is changed or downloaded until you press one. **Skip setup**
closes it, and **Setup** in her settings window brings it back.

## 2. Put her where you like

- Drag her with the mouse, also onto another monitor.
- Right-click her (on a Mac also Control-click) for the menu: figure, hide,
  settings, quit.
- `petrunner settings` opens her window, with her size, how see-through she is
  and which monitor she is on.
- `petrunner figure chibi` makes her small and round. She can then stand
  anywhere, and not only on the lower edge. `petrunner figure puppet` is the way
  back.

She stays out of the way of a program that fills the screen.

## 3. Connect her to your coding agent

**Setup** in her settings window has a button for each of these. By hand:

| You use | Do this |
|---|---|
| Claude Code in a terminal | Nothing more. Each new session connects by itself. |
| OpenCode 2 | Copy one file, see [its page](../plugins/opencode/README.md#install). |
| Pi | Copy one file, see [its page](../plugins/pi/README.md#install). |
| DeepSeek Harness | Copy one file and add one row, see [its page](../plugins/dsh/README.md#install). |
| Freebuff | One command, see [its page](../plugins/freebuff/README.md#freebuff-desktop). |

Now give your agent something to do and watch her. She thinks, reads, types and
runs along. When it waits for your approval she says so. When it is done she
cheers.

She follows one harness at a time. With several open, pick one under
**Connections** in her settings window.

## 4. Give her a voice

**Setup** in her settings window loads her voices with a button. In a terminal,
load them once. The script says what it loads, how large it is and under
which licence, and asks first:

    ~/.local/share/petrunner/0.2.1/get-voices.sh voice4

On Windows, double-click `get-voices.cmd` in her folder instead. On a Mac, leave
`voice4` away:

    ~/.local/share/petrunner/0.2.1/get-voices.sh

That is about 1.5 GB to download on Linux. Voice 4 is her main voice and needs a graphics
card with Vulkan and about 1 GB of its memory. Without `voice4` at the end you get the smaller
voice Light, about 0.6 GB, which needs no graphics card. Windows and the Mac have
Light only so far.

    petrunner voice on

On Windows and the Mac you can also switch the voice on in her settings window:
right-click her.

She now reads the end of each task aloud, a few sentences at most. The very first
line can take 25 seconds. `petrunner quiet`, or Quiet in her menu, stops her in
the middle of a word.

She hides things that look like passwords and keys, but cannot know them all.
Switch the voice off where that matters.

## 5. Talk to her

    petrunner listen on

or switch it on in her settings window. On Windows also look in **Settings >
Privacy & security > Microphone**: **Microphone access** and **Let desktop apps
access your microphone** have to be on. On a Mac, macOS asks the first time you
hold the sign whether **Petrunner** may use the microphone. Allow it, and hold
again. If you said no, switch it on under **System Settings > Privacy & Security >
Microphone**. A new version of her may make macOS ask again.

Hold the microphone sign beside her with the mouse, speak, and let go. Your words
go to the agent she follows. The microphone is open only while you hold.

To hold a key instead, in Hyprland (on Windows and the Mac, use the sign):

    bind = SUPER, M, exec, petrunner talk
    bindr = SUPER, M, exec, petrunner talk end

You can never approve anything by voice. That always happens on your screen.

## When something is wrong

| What you see | What helps |
|---|---|
| She does not appear | On Linux, start `petrunner` in a terminal and read what it says; GNOME and X11 are not supported yet. On Windows a box says why. On a Mac, run `petrunner` in Terminal. |
| She stands still while the agent works | Start a new session of the agent. Look under **Connections** whether another one is picked. |
| "My voice files are missing" | Do step 4. |
| She speaks with another voice than before | Voice 4 found no room on the graphics card, so Light spoke. Close a game or another AI program. |
| She heard you, but the agent did not get it | The words stay in her bubble with **Copy**. |

## Take her away

If you use Freebuff, first run `petrunner freebuff remove-hooks`. Then on Linux:

    petrunner quit
    rm -r ~/.local/share/petrunner ~/.config/petrunner
    rm -f ~/.local/bin/petrunner ~/.local/share/applications/petrunner.desktop

On Windows, choose **Quit** in her menu and delete the folders
`%LOCALAPPDATA%\petrunner` and `%APPDATA%\petrunner` (paste each into the address
bar of Explorer). She writes nothing into the registry.

On a Mac, choose **Quit** in her menu. Then:

    rm -r ~/.local/share/petrunner ~/.config/petrunner ~/.petrunner
    rm ~/.local/bin/petrunner

In Claude Code also `/plugin uninstall petrunner`. Her voices lie in
`~/.local/share/netrunner` (also on a Mac), on Windows in `%LOCALAPPDATA%\netrunner`, in the
folders `speech` and `voice4`. Netrunner uses the same ones, so delete them only
if you do not have it.
