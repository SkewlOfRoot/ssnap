mod app;
mod clipboard;
mod db;
mod editor;
mod theme;

use std::{env, error::Error, fs, io, path::PathBuf, process::ExitCode};

use app::App;
use db::Store;

/// Location of the snippet database. `SSNAP_DB` overrides the default in the
/// platform's user data directory.
fn database_path() -> io::Result<PathBuf> {
    if let Some(path) = env::var_os("SSNAP_DB") {
        return Ok(path.into());
    }
    let dir = dirs::data_dir()
        .ok_or_else(|| io::Error::other("could not determine the user data directory"))?
        .join("ssnap");
    fs::create_dir_all(&dir)?;
    Ok(dir.join("snippets.db"))
}

fn run() -> Result<(), Box<dyn Error>> {
    let path = database_path()?;
    // Open the database before entering the TUI so failures print normally.
    let store = Store::open(&path).map_err(|e| {
        format!(
            "could not open the snippet database at {}: {e}",
            path.display()
        )
    })?;
    // `ratatui::run` restores the terminal on exit, errors, and panics.
    ratatui::run(|terminal| App::new(store).run(terminal))?;
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("ssnap: {e}");
            ExitCode::FAILURE
        }
    }
}
