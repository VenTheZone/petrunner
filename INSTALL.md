# Install Petrunner with a coding agent

Give this file to an agent that can run commands on your computer and say:

> Install Petrunner for me. Connect it to the coding agent I use, start it,
> and check that it works. Ask before adding voice or microphone access.

## Instructions for the agent

Use the [v0.2.1 beta](https://github.com/VenTheZone/petrunner/releases/tag/v0.2.1).
Work as the signed-in desktop user, not as root or administrator. You don't
need a checkout, a GitHub account or a compiler for the downloads.

### 1. Check the desktop

Check the host OS and CPU, not just the shell. If you're in WSL, SSH, a
container or a cloud workspace, switch to the user's local desktop with their
permission or give them the steps for that desktop. Don't install on a remote host.

- **Windows 11:** x86-64. Use Windows PowerShell.
- **macOS 14.2 or newer:** Apple silicon. Use a native arm64 terminal.
- **Linux:** x86-64, glibc 2.35 or newer, Vulkan or GL, and Wayland with
  layer shell (e.g. KDE Plasma, Sway or Hyprland). GNOME and X11 don't work.
  Check the [runtime packages](https://github.com/VenTheZone/petrunner/blob/v0.2.1/README.md#download) if a library is missing.
  On NixOS, skip the binary download. Offer the [source build](https://github.com/VenTheZone/petrunner/blob/v0.2.1/README.md#build-and-start) instead.

Stop on an unsupported system. If the user hasn't named an agent and the choice
is unclear, ask which one to connect. A standalone install is fine too.

### 2. Install the desktop app once

**Claude Code 2.1.336 or newer in a terminal:** have the user enter these at
Claude's prompt, one at a time, not in a shell:

```text
/plugin install petrunner --marketplace VenTheZone/petrunner
/petrunner
```

Skip the first line if the plugin is already installed. Choose **Download** if
prompted. The plugin verifies and installs the app. Skip to step 4. Claude
Desktop and the VS Code extension don't support this plugin.

**All other agents or standalone:** use the same download helper as the Claude
plugin. It works without Claude. Save only the file for this OS in a new
private temporary folder. Compare its SHA-256 with the value below **before
running it**. Stop if the download or comparison fails. Don't pipe a download
into a shell.

| OS | Helper | SHA-256 of the helper |
|---|---|---|
| Linux or macOS | [get.sh](https://raw.githubusercontent.com/VenTheZone/petrunner/v0.2.1/plugins/claude/get.sh) | `49e84d6a0558c09bdfe1cff309ad5e73007e001cbc15ec02d49db248712f3eb9` |
| Windows | [get.ps1](https://raw.githubusercontent.com/VenTheZone/petrunner/v0.2.1/plugins/claude/get.ps1) | `7226873e67de8694b99afc10cf46a9641c3045b5029dbe41f6e9ccf9c70275d7` |

Use `sha256sum get.sh` on Linux, `shasum -a 256 get.sh` on macOS, or
`Get-FileHash .\get.ps1 -Algorithm SHA256` on Windows. From that folder, run
one command at a time, replacing `ACTION` as follows:

- Linux or macOS: `bash ./get.sh ACTION`
- Windows: `powershell.exe -NoProfile -File .\get.ps1 ACTION`

1. Run `find`. If it prints a path, reuse that installation. A local build
   takes precedence over the release. Don't replace it or claim you verified it.
2. If `find` exits 1 without a path or error message, run `info`. Show the
   user the download size, destination and licence. The artwork is for
   non-commercial use. Linux also gets an app launcher entry.
3. Run `install` only if `info` succeeded and the user wants the download.
   The helper checks the archive's SHA-256 before unpacking. Run `find` again
   and confirm the returned file exists. Stop on any error. Never delete a
   conflicting folder or disable OS protections to get past a warning.

### 3. Connect only the selected agent

For OpenCode, Pi or DeepSeek Harness, download the linked file into the temporary folder and
verify its SHA-256 as above. Create the destination directory if missing.
On Windows, `~` means the user's profile folder. Skip an identical file;
ask before replacing a different file. Don't install a second copy.

- **OpenCode 2:** copy [petrunner.ts](https://raw.githubusercontent.com/VenTheZone/petrunner/v0.2.1/plugins/opencode/petrunner.ts) to `~/.config/opencode/plugins/petrunner.ts`.
  SHA-256: `642e0f42df51a05565c7fccf13035d33d47eb9bdf2816d35a0efae96a9e8ff3a`.
  Start a new session from the desktop and send a prompt. OpenCode 1 isn't supported.
- **Pi:** copy [index.ts](https://raw.githubusercontent.com/VenTheZone/petrunner/v0.2.1/plugins/pi/index.ts) to `~/.pi/agent/extensions/petrunner/index.ts`.
  SHA-256: `896e92e5786f83123e9520de4f73a6ddbc65a4d3f44d4bfef5cbd18e9e649c42`.
  Restart interactive Pi. Print and SDK modes don't connect.
- **DeepSeek Harness:** copy [petrunner.mjs](https://raw.githubusercontent.com/VenTheZone/petrunner/v0.2.1/plugins/dsh/petrunner.mjs) to `~/.dsh/petrunner/petrunner.mjs`.
  SHA-256: `e074bce91a220d922ae6e7edcf6554c4821b164dc39f445430ad042195dfec45`.
  Then add [this row](https://github.com/VenTheZone/petrunner/blob/v0.2.1/plugins/dsh/README.md#install) to the list in `~/.dsh/cordis.patch.yml` without changing the rest. If
  `DSH_HOME` is set, use that folder instead of `~/.dsh`. Restart `dsh`.
- **Freebuff Desktop:** ask before changing `~/.agents/hooks.json`.
  With permission, run the executable from `find` with `freebuff add-hooks`.
  Ask the user to enable both entries in **Settings > Hooks**. On Windows,
  Freebuff needs Git for Windows to run hooks. These report
  terminal commands only. Leave [terminal chat access](https://github.com/VenTheZone/petrunner/blob/v0.2.1/plugins/freebuff/README.md#freebuff-in-a-terminal) off unless explicitly requested.
- **Standalone or another agent:** skip plugin setup. Tell the user if their
  agent has no supported integration.

### 4. Start and verify

If she isn't running, launch the executable from `find` by its full path,
quoted, without blocking the terminal. On macOS, use `open` on the enclosing
`Petrunner.app` for the downloaded build. Leave any security decision to the
user: Windows builds are unsigned and Mac builds aren't notarized.

On the first start a **Setup** window opens beside her. It can connect an agent
and load the voices, but does nothing until the user presses a button. Tell the
user they can finish it or press **Skip setup**. It stays in **Settings**.

Ask the user to confirm she appears and that right-clicking her opens
**Settings**. For a connected agent, try a harmless task such as listing the
current folder. Check **Connections** and watch for her to react. If you can't
see the desktop, mark those checks as pending, not passed.

Remove only your temporary downloads. Report the installed path, the selected
integration, what you verified and anything the user still needs to do.

**Optional:** [Voice and microphone setup](https://github.com/VenTheZone/petrunner/blob/v0.2.1/docs/how-to.md#4-give-her-a-voice)
is separate. Light downloads about 0.6 GB; Linux with Voice 4 downloads about
1.5 GB in total. Ask before downloading models, reading answers aloud or
turning on the microphone. Don't change those settings by default.
