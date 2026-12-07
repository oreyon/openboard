<p align="center">
  <img src="site/shared/icons/columns-light.png" alt="" width="96" height="96">
</p>

<h1 align="center">OpenBoard</h1>

<p align="center"><b>Plan. Organize. Execute.</b><br>
A small, native project manager for one person, on Mac, Windows, and Linux, with room for your AI agents.</p>

<p align="center">
  <a href="https://github.com/igorsyrbu/openboard/releases/latest/download/OpenBoard.dmg">Download for Mac</a> ·
  <a href="#windows-and-linux">Windows and Linux</a> ·
  <a href="#build-from-source-mac">Build from source</a> ·
  <a href="https://igorsyrbu.github.io/openboard/">Website</a>
</p>

<p align="center"><img src="site/shared/shots/readme-board.webp" alt="OpenBoard: a project's board in Kanban, with its modules and labels in the sidebar on a lavender theme." width="900"></p>

No accounts, no cloud, no seats. Your data stays in one file on your computer, and you can export it
as JSON whenever you like.

| The whole app | CPU when idle | Memory when idle | Accounts to make |
| --- | --- | --- | --- |
| 3.6 MB | 0.03% | 45 MB | 0 |

These are the Mac app's numbers, measured on a MacBook Air (M1, 16 GB) with sample data: the
installed app (agent command included), then CPU and memory a minute after launch with the window
open. The Windows and Linux numbers are in [desktop/README.md](desktop/README.md).

## Features

- **Kanban or List.** Backlog as the first column, your own lanes after it. Drag a card and the
  lane makes room; ⌘] and ⌘[ move it a lane, ⌘↩ marks it done.
- **Work items** with ids like `WEB-12`, four types, five priorities, colored labels, due dates,
  modules, and notes. Click a title to rename it in place (⇧⌘R).
- **Task panel** beside the board with Details and **History**: every change to a work item, one
  entry per change, what it was and what it became, with the time.
- **Projects as spaces.** The sidebar shows one project at a time: Overview, Work items, Modules,
  and Labels, then pins and folding sections. Swipe two fingers to the next project (⌥⌘→, ⌃1–⌃9)
  and the window takes its colors.
- **A theme per project**: up to three colors, a light or dark sidebar, transparency, and grain,
  with an SF Symbol or any emoji as its icon (⇧⌘T, ⌃⌘I).
- **Home** (⌘0): what's overdue, due this week, and in progress across every project. Each
  project's Overview, Modules, and Labels show how much is done.
- **⌘K** searches every project (titles, ids, notes, labels, modules; words in any order, any
  language) and runs commands.
- **Window**: ⌘S hides the sidebar and the window buttons with it, and it peeks in from the left
  edge; the sidebar resizes by its edge; the page sits in a frame on the theme (⌥⌘F). Liquid Glass
  on macOS 26, with glass or solid cards.
- **Archive** work items: off the board and out of search, history kept, back in a click.
- **Your data**: one SQLite file, export everything or one project as JSON (⇧⌘E, ⌥⌘E), import
  merged or replacing (⇧⌘I), and a daily JSON backup.
- **Settings**: light, dark, or system; accent color; card density and what cards show; ten app
  icons in black and white.
- **Agents**: the `openboard` command and its MCP server let Claude, Codex, or any agent list,
  add, edit, move, and archive work items. The app shows each change within a second. See
  [AGENTS.md](AGENTS.md).
- **Keyboard first**: every action has a menu item and a shortcut.

Try it with test data: File › Import… and pick `samples/sample-data.json`.

## Install

**Download** the [latest DMG](https://github.com/igorsyrbu/openboard/releases/latest/download/OpenBoard.dmg),
open it, and drag OpenBoard into Applications. The app isn't notarized, so the first time you open
it macOS says it can't check the developer: open System Settings › Privacy & Security, scroll
down, and click **Open Anyway**. You only do this once.

Updates will install themselves in a later release. Until then, download the new DMG from
[Releases](https://github.com/igorsyrbu/openboard/releases) and replace the app; your data stays
where it is.

## Windows and Linux

The same Rust core with a [GPUI](https://www.gpui.rs) window, in `desktop/`. Windows, or
Linux on Wayland or X11 with Vulkan (Ubuntu 24.04 or later).

From a release: download `OpenBoard-windows-x86_64.zip` or `OpenBoard-linux-x86_64.tar.gz` from the
[latest release](https://github.com/igorsyrbu/openboard/releases/latest), unpack it, and run the
installer in the `OpenBoard` folder: `powershell -ExecutionPolicy Bypass -File install.ps1` on
Windows, `./install.sh` on Linux. Neither needs administrator or root rights.

From the source, with Rust (https://rustup.rs; `desktop/rust-toolchain.toml` picks the version):

```bash
# Linux only: the headers GPUI builds against
sudo apt install build-essential pkg-config libxkbcommon-dev libxkbcommon-x11-dev \
  libwayland-dev libxcb1-dev libx11-xcb-dev libfontconfig-dev libfreetype-dev libvulkan-dev \
  libssl-dev libzstd-dev
git clone https://github.com/igorsyrbu/openboard
cd openboard
desktop/install.sh                                          # Linux
powershell -ExecutionPolicy Bypass -File desktop\install.ps1  # Windows
```

On Linux that installs `~/.local/bin/openboard`, a desktop entry, and the icon; `openboard` alone
opens the app, and with arguments it is the agent command (`openboard projects`, `openboard mcp`).
On Windows it installs `openboard-app.exe` (the app, with a Start menu shortcut) and `openboard.exe`
(the agent command) in `%LOCALAPPDATA%\Programs\OpenBoard`. The Inter font and the app icons are
inside the executable, so it looks the same everywhere. The data is
`~/.local/share/OpenBoard/OpenBoard.sqlite` on Linux and `%LOCALAPPDATA%\OpenBoard\OpenBoard.sqlite`
on Windows, with a daily JSON backup in `Backups` beside it.

It replaces the earlier GTK app and keeps its data and settings; the Windows installer removes the
GTK files the old app left. One difference: starting it again opens a second window instead of
raising the first. That is safe, since every window picks up the others' changes within a second.
Start time, memory, and idle CPU are in [desktop/README.md](desktop/README.md).

Shortcuts use Ctrl where the Mac uses ⌘: Ctrl K search and commands, Ctrl N new work item,
Ctrl Shift N new project, Ctrl 0 Home, Ctrl S sidebar, Ctrl ] and Ctrl [ move the selected item a
lane, Ctrl Return marks it done, Alt 1 to 9 switch projects, Ctrl , Settings.

Notes are Markdown, formatted as you type; the line with the caret shows its marks. A sideways
swipe on the sidebar goes to the next project. Right-click a project or a pin to move it. The app
icon is chosen in Settings.

## Build from source (Mac)

Requirements: macOS 15 or later, the Xcode Command Line Tools (`xcode-select --install`), and
Rust (`brew install rustup && rustup default stable`). Xcode itself isn't needed.

```bash
git clone https://github.com/igorsyrbu/openboard
cd openboard
./build.sh --open
```

This builds the Rust core, generates the Swift bindings, builds the app, installs it to
`~/Applications/OpenBoard.app`, and links the agent command to `~/.local/bin/openboard`.
`./build.sh --dmg` also writes `dist/OpenBoard-<version>.dmg`; `./build.sh --clean` removes all
build output.

## Agents

```bash
openboard help                                  # the guide, for people and agents
openboard add WEB "Fix the footer links" --label Bug
claude mcp add openboard -- openboard mcp       # or any MCP client
```

Agents use the same names and rules as the app, and archive instead of delete. The full guide is
[AGENTS.md](AGENTS.md).

## How it's built

```text
SwiftUI app (Sources/OpenBoard)        GPUI app (desktop/): Windows and Linux
   |  generated Swift bindings (UniFFI)   |  Rust, by path
Rust core (core/): models, rules, SQLite, export and import, the agent command
```

Data lives in `~/Library/Application Support/OpenBoard/OpenBoard.sqlite` on a Mac,
`~/.local/share/OpenBoard/OpenBoard.sqlite` on Linux, and `%LOCALAPPDATA%\OpenBoard\OpenBoard.sqlite`
on Windows. The website is in
[site/](site/README.md). The second half of [AGENTS.md](AGENTS.md) is the map of the code and its
rules, for people and agents changing it.

## Contributing

Issues and pull requests are welcome; see [CONTRIBUTING.md](CONTRIBUTING.md).

## License

[MIT](LICENSE)
