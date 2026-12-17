# ssnap MVP plan

## Goal

Build a keyboard-driven terminal application for creating and finding code
snippets on Windows and Linux.

## Technology

- Language: Rust
- Terminal UI: Ratatui
- Storage: local SQLite database
- Color theme: Dracula

## MVP scope

- Create, browse, edit, and delete snippets with a title and body.
- Edit multiline snippets inside the TUI and cancel edits without saving.
- Search titles and bodies case-insensitively.
- Confirm deletion before removing a snippet.
- Clearly report database errors without losing existing snippets.

Snippets are stored unencrypted; avoid storing secrets.

The database is `snippets.db` in the platform's user data directory under
`ssnap`. Set `SSNAP_DB` to use a different file (useful for testing).

## Milestones

1. **TUI foundation (done):** Launch a Dracula-themed interface on Windows and
   Linux, quit cleanly, and restore the terminal on exit.
2. **SQLite persistence (done):** Create and browse snippets and verify that
   they remain available after restarting.
3. **Editing and deletion (done):** Edit multiline snippets in the TUI with
   cursor movement, cancel edits without saving, and confirm before deleting.
4. **Search and reliability (done):** Filter by title or content
   case-insensitively and clearly report database errors.
   - `/` or `s` starts a live search (`s` works on any keyboard layout), `Enter`
     keeps the results, and `Esc` clears them.
   - A failed save keeps the form open with the typed text; a failed delete or
     load keeps the current list. Errors show in the footer until the next key.
   - Startup failures print the database path and the reason, then exit.
5. **Clipboard (done):** Copy the selected snippet's body with `c` (or `y`) and
   confirm it in the footer. Failures, such as no clipboard being available,
   are reported instead of ignored.
   - On Linux the copied text is served by the running ssnap process (X11 and
     Wayland), so it may disappear on exit if no clipboard manager is running.

## Out of scope for the MVP

Tags, syntax highlighting, and import/export.
