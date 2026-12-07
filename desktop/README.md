# openboard-desktop

A prototype of the OpenBoard window on [GPUI](https://www.gpui.rs) (through `gpui-kit`), for Windows
first, on the same Rust core as the macOS and Linux apps. It exists to decide whether a GPUI app is
worth building: it has the sidebar and every page (Home, Overview, Kanban and List with Filters and
Display, Modules, Labels, Archived), one-field prompts and delete confirmations, the task panel
with a Markdown notes editor, and picks up changes from the `openboard` command within a second. No
task forms, Settings, Ctrl K, date picker, or installer yet.

## Layout

- `src/main.rs` starts the app and loads the Inter font; `src/env.rs` reads the environment below.
- `src/workspace.rs` the window, its state, reload (render never reads the store), and `act` for
  every write. `src/sidebar.rs` the sidebar; `src/board.rs` the Kanban board; `src/pages/` Home,
  Overview, List, Modules, Labels, Archived, and the Filters and Display menus (`menus.rs`).
- `src/panel.rs` the task panel beside the page, like the GTK app's: Details and History tabs, crumb,
  title, properties, and notes. It writes only the fields the user changed, so an agent's edit to
  another field is kept. Title saves on Enter and blur; notes on blur and 2 s after the last key;
  both also when the panel closes, another task opens, or the window closes.
- `src/notes.rs` the notes editor, built here because `gpui-kit`'s textarea can't hide marks or size
  lines: Markdown formatted as it is typed (the line with the caret shows its marks, the others hide
  them), headings, lists, checklists, quotes, fenced and inline code, rules, bold, italic,
  strikethrough, links, Ctrl B and Ctrl I, mouse selection, IME, copy and paste, and undo.
  `src/markdown.rs` parses a line (the GTK app's rules); `src/buffer.rs` holds text, selection,
  composition, and undo without GPUI.
- `src/parts.rs` shared chips, rows, and blocks; `src/menu.rs` context menus; `src/dialogs.rs`
  prompts and confirmations; `src/settings.rs` the GTK app's `settings` file beside the store;
  `src/dates.rs` and `src/state.rs` dates and view state.
- `src/theme.rs` colors for light and dark, ported from the GTK app; `src/grain.rs` the theme grain
  (the GTK app's 128 px tile, drawn at 64 px over the window, half strength on the page, cached);
  `src/assets.rs` the icons.
- `src/ui_tests.rs` headless UI tests (`test-support`): click, type, drag, IME composition.
- `tools/measure.ps1` start time, working set, idle and minimized CPU (`METRIC` lines).
- `tools/shot.ps1` a PNG of the window through `PrintWindow`, light or dark, any view, project, and
  open task (`-Task OB-7/notes`).
- `tools/agent-check.mjs` adds a task with the `openboard` command and prints how long the window
  took to show it (`AGENT delay_ms=`).
- `tools/licenses.mjs` checks every dependency's license for Windows and Linux targets.

## Toolchain

`rust-toolchain.toml` pins Rust 1.100.1 (`gpui-pre` needs `mem::DropGuard`). Run `cargo` from inside
`desktop/`; `--manifest-path` from elsewhere picks the default toolchain.

```
cargo fmt --check
cargo clippy --locked --no-deps --all-targets -- -D warnings
cargo test --locked
cargo build --release
```

The first build compiles about 500 crates.

## Environment

| Variable | Meaning |
|---|---|
| `OPENBOARD_STORE` | SQLite file to open. Required: the prototype never opens the real store. |
| `OPENBOARD_SEED` | Export file imported when the store has no projects (e.g. `samples/sample-data.json`). |
| `OPENBOARD_APPEARANCE` | `light`, `dark`, or unset to follow the system. |
| `OPENBOARD_STARTUP_LOG` | File that gets the Unix time in ms of the first frame. |
| `OPENBOARD_VIEW` | First page: `home`, `overview`, `board`, `list`, `modules`, `labels`, `archived`. |
| `OPENBOARD_PROJECT` | Key of the project to open (e.g. `WEB`). |
| `OPENBOARD_TODAY` | A fixed day (`YYYY-MM-DD`, at 23:59) for due dates and the greeting. |
| `OPENBOARD_TASK` | Task to open in the panel at start: `OB-7`, `OB-7/notes` (notes focused), or `OB-7/history`. |
| `OPENBOARD_OPEN` | Dialog or picker to open at start: `new-task`, `new-project`, `project`, `settings`, `search`, `icon`, `theme` (`shot.ps1 -Open`). |
| `OPENBOARD_RELOAD_LOG` | File that gets one line of Unix ms per frame after a reload from polling. |

```powershell
$env:OPENBOARD_STORE = "$env:TEMP\ob\store.sqlite"; $env:OPENBOARD_SEED = "$PWD\samples\sample-data.json"
.\desktop\target\release\openboard-desktop.exe
```

## Measuring

From the repository root, after a release build:

```
powershell -NoProfile -File desktop/tools/measure.ps1
powershell -NoProfile -File desktop/tools/shot.ps1 -Out $env:TEMP\board.png -Appearance dark
```

`measure.ps1` starts the app five times (the first run is dropped), then keeps the last one open:
20 s to settle, 60 s idle, 60 s minimized. `-Quick` shortens this for smoke checks; its numbers are
not comparable. Close other builds and apps while measuring.

## Status

Prototype, December 2026, Ryzen 5 3600, 144 Hz display, board of the sample project (last run
after the task panel and notes editor: 251 ms, 62 MB, 0.03 % idle, 0.05 % minimized, with one
earlier run at 0.16 % and 0.44 %; a change from the command
shows within a second, 27 to 413 ms in two runs):

| | Result | Limit |
|---|---|---|
| Start to first frame | 250 to 280 ms | 450 ms |
| Working set | 57 to 63 MB (62 with the panel) | 120 MB |
| CPU, idle window | 0.13 to 0.55 % of a core | 0.5 % |
| CPU, minimized | 0.05 to 0.13 % | 0.5 % |
| Release exe | 13.5 MB | |

Emoji (color, ZWJ sequences) and Chinese, Japanese, and Korean text render without missing glyphs;
flags show as letters, as everywhere on Windows. Idle CPU varies the most and crossed the limit in
one of two runs: GPUI's vsync thread redraws on every display refresh. IME input still needs a
check by hand.
