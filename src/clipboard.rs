/// Somewhere text can be copied to. Abstracted so tests don't touch the real clipboard.
pub trait Clipboard {
    fn set_text(&mut self, text: &str) -> Result<(), String>;
}

/// The operating system clipboard.
///
/// The handle is created on first use and then kept: on Linux the copied text
/// is served by the owning process, so it must stay alive while ssnap runs.
#[derive(Default)]
pub struct SystemClipboard {
    handle: Option<arboard::Clipboard>,
}

impl Clipboard for SystemClipboard {
    fn set_text(&mut self, text: &str) -> Result<(), String> {
        if self.handle.is_none() {
            let handle = arboard::Clipboard::new().map_err(|e| e.to_string())?;
            self.handle = Some(handle);
        }
        match self.handle.as_mut() {
            Some(handle) => handle.set_text(text).map_err(|e| e.to_string()),
            None => unreachable!("the clipboard handle was just created"),
        }
    }
}
