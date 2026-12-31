# Petrunner

Petrunner is a desktop pet for Linux, Windows and macOS. She lets you know
when your coding agent needs you, finishes a task or hits an error.

![Petrunner waves, shows what a coding agent does, listens, and tells jokes](docs/showcase.webp)

[Watch with sound](https://github.com/VenTheZone/petrunner/raw/main/docs/showcase.mp4)
(2:43, 9.6 MB). The demo uses a simulated agent. The Anime style isn't available yet.

**Give your coding agent [INSTALL.md](INSTALL.md)** and say "Install Petrunner for me."
Prefer to [set her up yourself](docs/how-to.md)?

The first start opens **Setup**: it checks what is there, connects your agent,
loads her voices if you want them and tests your microphone. You can skip it and
open it again in her settings window.

Drag her to any monitor. Clicks beside her go straight through. Turn on voice
and she'll read replies aloud. With the mic on, you can [talk to your agent](#talking-to-her).

She's fan-made, not affiliated with DeepSeek.

| Harness | How she follows it |
|---|---|
| [Claude Code](plugins/claude/README.md) | plugin, in the terminal only |
| [OpenCode 2](plugins/opencode/README.md) | plugin |
| [Pi](plugins/pi/README.md) | extension |
| [DeepSeek Harness](plugins/dsh/README.md) | plugin, in web and editor sessions |
| [Freebuff](plugins/freebuff/README.md) | from outside, and she sees less |

## Download

Linux:
[petrunner-0.2.1-x86_64-linux.tar.gz](https://github.com/VenTheZone/petrunner/releases/download/v0.2.1/petrunner-0.2.1-x86_64-linux.tar.gz)
holds `petrunner`, `petrunner-window`, `nr-voice`, `get-voices.sh` and the
licences, and needs glibc 2.35 or newer (Debian 12, Ubuntu 22.04 or later). It
holds no voice: `./get-voices.sh` loads them, see [Her voice](#her-voice).
Unpack it into `~/.local/share/petrunner/0.2.1`, where the plugins look for her,
and start `./petrunner`. These come from your system:

| For | Debian, Ubuntu | Fedora | Arch |
|---|---|---|---|
| Sound | `libasound2` (`libasound2t64` on newer releases) | `alsa-lib` | `alsa-lib` |
| Wayland and keys | `libwayland-client0` `libwayland-egl1` `libxkbcommon0` | `libwayland-client` `libwayland-egl` `libxkbcommon` | `wayland` `libxkbcommon` |
| Graphics | `libegl1` `libvulkan1` `mesa-vulkan-drivers` | `libglvnd-egl` `mesa-libEGL` `vulkan-loader` `mesa-vulkan-drivers` | `libglvnd` `mesa` `vulkan-icd-loader` and your card's Vulkan driver |
| Dark bubble, less motion | `dbus-bin` | `dbus-tools` | `dbus` |

With an NVIDIA card the graphics driver is NVIDIA's own instead of Mesa's. A
desktop has most of these already, and a font, which her bubble needs.

On NixOS the programs do not start as they are; the plugins need your own build
there. A download unpacked by hand runs in `steam-run`, which
is unfree:

    NIXPKGS_ALLOW_UNFREE=1 nix shell --impure nixpkgs#steam-run -c steam-run ./petrunner

Windows 11, as a beta:
`petrunner-0.2.1-x86_64-windows.zip` from the
[release page](https://github.com/VenTheZone/petrunner/releases) holds
`petrunner.exe`, `petrunner-window.exe`, `nr-voice.exe`, `get-voices.cmd` and the
licences. Extract it into `%LOCALAPPDATA%\petrunner\0.2.1` and double-click
`petrunner.exe`. It is not signed; [the guide](docs/how-to.md#on-windows-by-hand)
says what Windows asks then.

A Mac with an Apple chip and macOS 14.2 or newer, as a beta:
`petrunner-0.2.1-aarch64-macos.zip` from the
[release page](https://github.com/VenTheZone/petrunner/releases) holds
`Petrunner.app`, with the three programs inside, `get-voices.sh` and the
licences. Unpack it into `~/.local/share/petrunner/0.2.1`. It is signed for its
own build only and not notarized;
[the guide](docs/how-to.md#on-a-mac-by-hand) says what macOS asks then.

## On a Mac

Voice 4, `petrunner mic freebuff` and Intel Macs are not there so far.
Her settings and the voices lie where Linux has them, `~/.config/petrunner` and
`~/.local/share/netrunner`. Her door is in `~/.petrunner`. She is on every Space,
but not over a program that fills the screen, and her microphone stays closed
there. Started from a terminal or by a plugin she is opened by macOS, so that the
question for the microphone is hers and not the terminal's. What follows is
written for Linux where it names Wayland or Linux paths.

GitHub's Macs build her, pack the zip and try her from it, the microphone and
the voice in her window with stand-ins. A real microphone or loudspeaker, the
question for the microphone, several monitors, a full-screen program, Gatekeeper
and a person using her have not been tried.

## On Windows

Voice 4 and `petrunner mic freebuff` are Linux only so far. The voices
and Parakeet lie in `%LOCALAPPDATA%\netrunner\speech`, her settings in
`%APPDATA%\petrunner`. A terminal does not wait for `petrunner.exe`. What follows
is written for Linux where it names Wayland, Unix sockets or paths.

GitHub's Windows machines build her, pack the zip and try her from it. A real
graphics card, loudspeaker, microphone, several monitors and a person using her
have not been tried.

## Needs

A Wayland desktop with a layer shell (Hyprland, Sway, KDE, niri, COSMIC; only
Sway and Hyprland have been tried). GNOME and X11 do not work yet. The puppet needs a
graphics card with Vulkan or GL. Sound goes out through ALSA, which PipeWire
and PulseAudio answer to; building needs its headers. Copy needs a compositor
with `zwlr_data_control`.

## Build and start

This is for Linux. How Windows and the Mac are built stands in
`.github/workflows/windows.yml` and `mac.yml`.

The folder `netrunner` holds what she shares with Netrunner, a project of the
same author: the crate `her` moves and draws the character, the crate `rules`
says what of an answer may be shown and said, `voice` hears and speaks, and `art`
holds the pictures, which are built into the program. On NixOS put `./shell.sh`
in front.

    cargo build --release
    petrunner                       # where she was last
    petrunner size 260              # her height, 80 to 1000
    petrunner figure chibi          # or puppet
    petrunner see-through 60        # how much of her is there, 25 to 100
    petrunner monitor DP-1          # onto that monitor
    petrunner hide                  # and petrunner show
    petrunner connect claude        # which connected harness she listens to
    petrunner voice on              # or off; see Her voice
    petrunner voice light           # or voice4
    petrunner volume 60             # 0 to 100
    petrunner quiet                 # stop what she is saying
    petrunner listen on             # or off; see Talking to her
    petrunner talk                  # she listens, until petrunner talk end
    petrunner copy                  # the words her bubble kept
    petrunner settings              # the settings window, see below
    petrunner about
    petrunner quit

Only one of her runs; the words go to that one, or start her. She keeps them in
`~/.config/petrunner/settings.json` (or under `XDG_CONFIG_HOME`), and only she
writes that file.

The puppet is a half figure, so she stands on the lower edge of a monitor and
moves along it. The chibi stands anywhere.

Right-click her for a menu: figure, hide, settings, quit, and Quiet while she
speaks. A bubble
above her says when an agent waits for your approval, is done or has failed; a
click closes it. Both are white, or dark where the desktop is set so (asked
through the desktop portal with `dbus-send`). Where the desktop asks for less
motion, she breathes and blinks and nothing else moves by itself.

She moves for 30 seconds after the pointer was last on her or an agent last did
something new, then stands still and nothing is drawn.

## Her voice

Off until you say `petrunner voice on`, or switch it on in the settings window.

The sound is made by `nr-voice`, which has to lie beside `petrunner`, as it does
in the download. To build it, in the folder `netrunner`:

    voice/get-lib.sh                 # fetches sherpa-onnx and checks its sum
    cargo build --release -p nr-voice
    cp target/release/nr-voice ../target/release/

Her models are loaded by `get-voices.sh`, which lies beside her in a download
and at the top of the project:

    ./get-voices.sh             # Parakeet, with which she hears you, and the voice Light
    ./get-voices.sh voice4      # Voice 4, and the two above where they are missing

It first says what it loads, how large it is, who made it and under which
licence, and asks. `--yes` skips the question; without a terminal and without
`--yes` it loads nothing. It needs `curl` and `bzip2`, checks each download
against a SHA-256 written in it, and leaves a folder that is already there as it
is. The folders are those of Netrunner, `speech` and `voice4` in
`~/.local/share/netrunner` (or under `XDG_DATA_HOME`), so where Netrunner has
them, nothing is loaded.

Parakeet v2 is by NVIDIA (CC BY 4.0; `nr-voice` asks for it also to speak).
Light is Supertonic 3 by Supertone (OpenRAIL-M, with its rules of use). Voice 4
is the main voice and is used when its folder is there: Qwen3-TTS by the Qwen
team (Apache-2.0) with voice samples by VenTheZone (CC BY-NC-SA 4.0,
non-commercial). Please do not use her voice to deceive anyone. It needs a
graphics card with Vulkan and about 1 GB of it; without card or files Light
speaks. If her voice program or files are
missing, or the voice makes no sound of a line, she says so in a bubble.

What she says:

- Only the final answer of the harness and session she follows, and of it about
  three sentences or 400 letters, then "The rest is on screen." Code blocks and
  tables are named and not read. The bubble shows the same words.
- **Secrets are hidden** by their shape and by the words beside them, in the
  bubble and in the voice. This is never complete: she does not know your keys,
  and a password of plain words with no label gets through. Switch the voice off
  where that matters.
- When the session she follows waits for your approval she says "I need your
  approval. It's on your screen.", once for each, and drops what she was saying.
  You answer on your screen, never by voice.
- The newest answer wins. Typing in the session, Quiet in her menu,
  `petrunner quiet`, a click on the bubble, hiding her and voice off stop her in
  mid-word. A session that closes by itself, or a harness that leaves, lets her
  finish the answer.
- Her tone follows the words: cheerful, sorry, surprised or calm. Where they do
  not say clearly, she keeps her usual one.
- An answer that arrives while she is hidden, or in another harness or session,
  is not said.

The first line on a PC, or after a new graphics driver, can take 25 seconds; she
prepares when the voice is switched on, and when you send a prompt. Later lines
start within a second or two. Voice 4 gives its card memory back after two unused minutes, and `nr-voice`
ends after ten. If it takes over 60 seconds for a line, she ends it and tries
once more; after that she stays silent until you switch the voice off and on. Without a sound device
she is silent and the bubble works.

A link sends answer text only while the voice is on and she is not hidden, and
she drops text that comes at another time. She keeps it in memory until the bubble closes and writes it into no file or log.
Core dumps are off for her and `nr-voice`, as a stored one would hold the text.

## Talking to her

Her microphone is off until you switch it on: `petrunner listen on`, or the
Voice page of the settings window. It takes Parakeet from the folder
[Her voice](#her-voice) names, and `nr-voice` beside her. Her voice may stay off.

Hold the microphone sign by her with the mouse, speak, let go. Or bind a key to
`petrunner talk` on press and `petrunner talk end` on release. In Hyprland, with
`petrunner` on your `PATH`:

    bind = SUPER, M, exec, petrunner talk
    bindr = SUPER, M, exec, petrunner talk end

With a Lua config:

    hl.bind("SUPER + M", hl.dsp.exec_cmd("petrunner talk"))
    hl.bind("SUPER + M", hl.dsp.exec_cmd("petrunner talk end"), { release = true })

If the release is missed, say because
you let go of SUPER first, she stops after 60 seconds.

- **The microphone is open only while you hold**, 60 seconds at most. It is not
  opened at her start or by the settings page. While it is open her sign shows a
  red dot, a ring, LISTENING and the folder of the session that gets the words.
  Where the sign cannot be seen (hidden, under a fullscreen window, no monitor)
  the microphone stays closed, or closes and nothing is sent.
- **Words go out when you let go**, as a prompt to that session of the harness
  she follows, with a note that they were spoken and may hold mistakes. The
  bubble shows what she heard. Read it: a wrong word reaches the agent too.
- **She never answers an approval.** While that session waits for one, nothing
  is sent, and a bare yes or no is dropped. A harness set to act without asking
  acts on spoken words without asking.
- "Stop" only makes her quiet. It does not stop the agent.
- Where the harness does not take the words, or does not answer in 5 seconds,
  they stay in the bubble with **Copy** (also `petrunner copy`). Closing the
  bubble drops them.
- With nothing open she cannot send, and does not open the microphone. OpenCode
  lets go of her after ten idle minutes: type once there first.
- With Freebuff, `talk` presses [Freebuff's own microphone](#freebuffs-microphone)
  button and `talk end` presses it again. Where that button cannot be had she
  hears you herself and offers Copy.
- Quit and `SIGTERM` stop Freebuff's recording first. A crash cannot, so look at
  Freebuff's microphone after one.

Sound and words stay in memory and go into no file, log or command line of hers.
The bubble hides secrets as it does for answers, never completely; Copy gives the
words as heard, and a clipboard history may keep them.

She records through PulseAudio or PipeWire where one answers, else through ALSA.
A monitor of your loudspeaker is not used as a microphone.

## Settings window

    cargo build --release -p petrunner-window
    petrunner settings

A program of its own, built with GPUI, that runs only while its window is open;
none of it is in her. It has to lie beside `petrunner`. A second start brings
the open window forward.

- **Look**: figure, size, see-through, monitor, hide. Each change reaches her
  at once; "Saved" appears when she has answered.
- **Poses**: the puppet's head, eyes, brows, mouth, lean, hair, tail and arms
  by sliders. Poses are kept by name in `petrunner/poses.json` beside her
  settings; a file that cannot be understood is kept and the list starts empty.
  "Show on desktop" has her hold the pose while the window is open.
- **Voice**: her voice on or off, which voice, volume. The microphone on or
  off, which one, and a level meter while you hold "Hold to test".
- **Connections**: which connected harness she listens to.
- **About and licences**.

Every control is reached with Tab and worked with Enter, space or the arrow
keys. The window needs 900 by 600 pixels. Its fonts, Rajdhani and Share Tech
Mono (SIL Open Font License 1.1), are in
`netrunner/window/fonts`.

## Harnesses

The harness you pick is remembered while she runs: when its link ends and
comes back, she listens to it again.

A harness's plugin starts `petrunner link NAME` and writes one JSON object a
line to it; the child passes them to her and starts her if need be.
`check/pretend.sh` does what a plugin would:

    check/pretend.sh target/release/petrunner

The child and she speak over a Unix socket in `petrunner/` under
`XDG_RUNTIME_DIR`. The folder is yours alone, a key in it is new at each start
and has to open every connection, and lines are at most 32 KB. That keeps out
other accounts, web pages and the network; a program that runs as you can read
the key. What comes through is shown or dropped, never written down.

The settings window knocks at the same door. It may also send
`{"t":"pose","pose":{...}}`, with whole numbers within the limits in
`src/pose.rs`, and `{"t":"pose"}` to let her go. A harness's `pose`, `set` and
`quit` are ignored.

A link that a plugin started hands her nothing of the harness's environment but
what her window needs, so no API key reaches her. Started like that, she goes by
herself ten minutes after the last harness has left.

## Freebuff's microphone

    petrunner mic freebuff

Presses Freebuff Desktop's own dictation button once: "Start dictation", or
"Stop dictation" while it records. Freebuff records and writes the words into
its own box. Petrunner's microphone stays closed and nothing is sent. `talk`
presses it the same way when she follows Freebuff.

It goes through the desktop's accessibility service (AT-SPI), which has to be
installed and switched on **before Freebuff starts**. Switched on later, close
Freebuff and open it again. Petrunner changes no setting itself.

- NixOS: `services.gnome.at-spi2-core.enable = true;`, then log in again. Other
  desktops mostly have the service (package `at-spi2-core`) already.
- Switch it on:
  `busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true`.
  Where the desktop has GNOME's settings,
  `gsettings set org.gnome.desktop.interface toolkit-accessibility true` keeps it
  after logging out; otherwise run the first line at each login (in Hyprland,
  `exec-once`).
- To switch it off again: the same `busctl` line with `b false`,
  `gsettings set org.gnome.desktop.interface toolkit-accessibility false` if you
  used that, take the `exec-once` line out, then restart your programs.
- While it is on, other programs tell the desktop what they show too, and any
  program that runs as you can read that and press their buttons.

It reads the names of the applications on the accessibility bus to find those
called `freebuff` that run as you. It asks their windows for toggle buttons and
compares those buttons' names. It reads no other text, and keeps and logs
nothing. It presses nothing when there is no such button or more than one, when
the window shows more than one page side by side, when the button is greyed out,
and while Freebuff is still at work on the last recording. A program of yours
could call itself `freebuff`; it would then get the press, and nothing else.

The press can move the keyboard focus to the microphone button, and Freebuff may
move it back. Look where the cursor is before you press Enter: in the box, Enter
sends. A window that was minimised before she ever looked at it has to be opened
once.

Tried with a stand-in Electron 45 application under Sway, labwc and Openbox
(X11), not with Freebuff itself, and not under Hyprland, KDE or GNOME.

## Tests

    cargo test
    cargo test -p petrunner-window
    ALSA_PULSE=$(nix build --no-link --print-out-paths nixpkgs#alsa-plugins)/lib/alsa-lib/libasound_module_pcm_pulse.so \
    nix shell nixpkgs#{sway,grim,wev,pulseaudio,wl-clipboard,dbus} -c ./shell.sh cargo test --release -- --include-ignored

The last also runs her on a headless desktop with two monitors, which nobody
sees: it drags her, clicks on and beside her, takes a monitor away, starts
twenty links at once and knocks at her door without the key. Her voice is tried
there with a stand-in for `nr-voice` and a PulseAudio of the test's own that
has no loudspeaker. Listening is tried with that server's made
microphone, never a real one.

`cargo test` needs `dbus-daemon`: the test of `mic freebuff` starts a private one
with a pretend accessibility bus on it.

## Licence and credits

Character art: whale-girl design by
[上善无形](https://www.bilibili.com/opus/1231977657712771073), maid version by
[ZipZipPipe](https://t.bilibili.com/1231980045693616162), redrawn with changes.
Art is [CC BY-NC-SA 4.0](https://creativecommons.org/licenses/by-nc-sa/4.0/)
(non-commercial), code is [MIT](LICENSE). This covers the program too, as the
pictures are inside it: no paid version, no ads, no merchandise. The MIT licence
covers the code only, not the pictures.

The creators named above have not reviewed or endorsed this project. It is not
affiliated with or endorsed by DeepSeek.
