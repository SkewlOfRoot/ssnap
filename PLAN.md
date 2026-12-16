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
   - Known limitation: the create form only supports appending and
     backspacing; cursor movement comes with milestone 3.
3. **Editing and deletion:** Edit multiline snippets in the TUI, cancel edits
   without saving, and confirm before deleting.
4. **Search and reliability:** Filter by title or content case-insensitively
   and clearly report database errors.

## Out of scope for the MVP

Tags, clipboard support, syntax highlighting, and import/export.
