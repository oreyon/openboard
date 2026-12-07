# Changelog

Semua perubahan penting OpenBoard dicatat di sini. Entri ditulis oleh
`scripts/release.sh` dari Conventional Commits.

## [Unreleased]

## [0.2.0] - 2026-12-08

### Added

- feat(windows): run the GTK app natively on Windows (4a6507c)
- feat(desktop): add GPUI prototype crate with window, Inter, and project colors (28544f6)
- feat(desktop): add measure and screenshot scripts for the GPUI prototype (a9fa086)
- feat(desktop): add sidebar and kanban board from store data (5757fb6)
- feat(desktop): drag cards between lanes and add new tasks inline (79ed09f)
- feat(desktop): add workspace state, settings, dates, and reload (5e0b77d)
- feat(desktop): keep the component theme in step with the app (d3e444a)
- feat(desktop): add prompt, confirm, and error dialogs (5a74f8e)
- feat(desktop): add shared menu helper for dots button and right-click (f1fac21)
- feat(desktop): add sidebar and page shell (0e6af5b)
- feat(desktop): complete Kanban board and add List view (e600d47)
- feat(desktop): add Filters and Display menus to the work items toolbar (89416bd)
- feat(desktop): add Home and Overview pages (fd4de19)
- feat(desktop): add Modules, Labels, and Archived pages (e1c7b43)
- feat(desktop): theme grain, agent check, and screenshot options (b01890e)
- feat(desktop): add task panel module draft (not wired yet) (40abed7)
- feat(desktop): wire task panel with title and notes autosave (5a48cb0)
- feat(desktop): edit task properties and show history in panel (d867d09)
- feat(desktop): add per-line Markdown parser for notes (7482ec3)
- feat(desktop): add text buffer model for the notes editor (1564831)
- feat(desktop): Markdown notes editor in task panel (c3b3db9)
- feat(desktop): mouse, vertical motion, and clipboard in notes editor (6edc06c)
- feat(desktop): add window shortcuts and keep focus on a layer (3e57fca)
- feat(desktop): add New work item form (77f9c1f)
- feat(desktop): add emoji catalog data and search (0219735)
- feat(desktop): port theme editor logic to gpui without widgets (6da2464)
- feat(desktop): add icon picker layer for projects (88afc3d)
- feat(desktop): add the theme editor (0d63ffa)
- feat(desktop): add project form and project deletion (f97618d)
- feat(desktop): add export, import and daily backups (9d01753)
- feat(desktop): add Settings dialog and app icon (b2d1d99)
- feat(desktop): add Ctrl K command palette (fc9ed2d)
- feat(desktop): add keyboard focus and close remaining GTK parity gaps (611391c)
- feat(desktop): open a dialog at start with OPENBOARD_OPEN (2d7dbef)
- feat(desktop): make every button reachable from the keyboard (06775af)
- feat(desktop): scroll the Tab-focused element into view (2801b9f)
- feat(desktop): turn the GPUI window into a real app entry point (5b6e45d)
- feat(desktop): pick a fallback font per OS and verify the Linux build (7d04855)
- feat(desktop): put the launcher icon in place on the first Linux run (704ff75)
- feat(desktop): add Windows and Linux installers without GTK (d5609b6)

### Changed

- perf(windows): halve startup time by installing the Inter font (998cdef)
- perf(windows): start in under half a second (99591cc)
- refactor(desktop): move shared parts out of the board (19cf133)

### Fixed

- fix(linux): fill the emoji picker on newer GTK (36066eb)
- fix(desktop): dark priority bars on glass chips (3f54dc9)
- fix(desktop): keep Escape order for panel under popovers and new task (9028d0c)
- fix(desktop): make notes paste its own undo step (329bdd9)
- fix(desktop): keep unpolled agent edits and scroll to caret at once (30fb105)
- fix(desktop): drop cards at the right index in a scrolled lane (337f2ad)
- fix(desktop): make install.sh executable and fix AGENTS.md asset notes (71a6469)

### Other

- Add Cloudflare Web Analytics to the website (a20f3b0)
- Add a Linux app (GTK 4) on the same Rust core (652b004)
- Fix what a pass with real clicks and keys found in the Linux app (54fea51)
- Check the Linux app in CI (1a50919)
- Use Apple's strip in build.sh (1a67260)
- bugfix: wrapped list lines, strikethrough and code boxes in notes (8c4078c)
- Linux: icon picker, theme editor and closer Mac parity in forms and menus (3c4ef29)
- Linux: carry the font and icons in the binary, and ship it in releases (3bc0597)
- Linux: Liquid Glass cards and the app icon in the sidebar, as on the Mac (f06707d)
- chore: keep LF line endings in shell scripts (e4c0f9d)
- chore(desktop): add license check script for dependencies (36a5139)
- docs(desktop): add README for the GPUI prototype (7639e09)
- docs(desktop): describe pages, grain, and agent check in the README (2062ec2)
- docs(desktop): document task panel and notes editor, add shot -Task (fa26425)
- test(desktop): check Escape closes form after a dropdown pick (aca4562)
- test(desktop): assert Tab stays inside the open dialog (9eef081)
- docs(desktop): document dialogs and shortcuts, add close tooltip (f3a9968)
- ci: build and test desktop on Windows and Linux, release both (8a289fa)
- chore: remove the GTK app and document the GPUI desktop app (73aebc0)
- docs: drop the unverified Windows version from the README (5de6d0a)
- chore: add release script and changelog (e8b11d3)
