# ssnap

A keyboard-driven terminal app for saving and finding code snippets, built with
Rust and [Ratatui](https://ratatui.rs) and themed with
[Dracula](https://draculatheme.com). Snippets are stored in a local SQLite
database. It runs on Windows and Linux.

## Features

- Create, edit, and delete snippets with a title and a multiline body
- Live search across titles and bodies, ignoring case
- Copy a snippet's body to the clipboard with one key
- Errors are shown in the app without losing what you typed or what is listed

## Build and run

You need a recent stable [Rust toolchain](https://rustup.rs) (edition 2024) and
a C compiler, because SQLite is built from source. On Windows that means the
"Desktop development with C++" workload of the Visual Studio Build Tools.

```sh
cargo run --release
```

## Keys

### Snippet list

| Key                  | Action                          |
| -------------------- | ------------------------------- |
| `↑` / `↓`, `k` / `j` | Move the selection              |
| `n`                  | New snippet                     |
| `e` or `Enter`       | Edit the selected snippet       |
| `c` or `y`           | Copy the selected body          |
| `d` or `Delete`      | Delete (asks for confirmation)  |
| `s` or `/`           | Search                          |
| `Esc`                | Clear the search, or quit       |
| `q`, `Ctrl+C`        | Quit                            |

### Search

Results update as you type. `↑` / `↓` move through the results, `Enter` keeps
the results and returns to the list, and `Esc` clears the search.

### Editing a snippet

| Key                            | Action                                     |
| ------------------------------ | ------------------------------------------ |
| `Ctrl+S`                       | Save                                       |
| `Esc`                          | Discard changes                            |
| `Tab` / `Enter` (in the title) | Move to the body                           |
| `Tab` (in the body)            | Insert four spaces                         |
| `Shift+Tab`                    | Back to the title                          |
| Arrows, `Home`, `End`          | Move the cursor                            |
| `↑` (on the body's first line) | Go to the title                            |
| `Backspace`, `Delete`          | Delete text                                |

A snippet needs a title. If saving fails, the form stays open with your text.

## Data

Snippets live in `snippets.db` inside an `ssnap` folder in your user data
directory:

- Windows: `%APPDATA%\ssnap`
- Linux: `~/.local/share/ssnap`

Set the `SSNAP_DB` environment variable to use a different file. Snippets are
stored unencrypted, so don't keep secrets in them.

## Clipboard on Linux

Copied text is served by the running ssnap process (X11 and Wayland). If no
clipboard manager is running, it can disappear when you quit ssnap.

## Development

```sh
cargo test
cargo clippy --all-targets
```

The project plan and milestones are in [PLAN.md](PLAN.md).
