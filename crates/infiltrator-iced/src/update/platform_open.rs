//! Platform directory-open helper for the Iced shell.
//!
//! Kept beside `update::ui` rather than inside it so the command dispatcher
//! stays within its structural budget.

use lurker_core_contract::error::InfiltratorError;
#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
use std::io;
use std::path::Path;
use std::process;

pub(super) fn open_directory(path: &Path) -> Result<(), InfiltratorError> {
    #[cfg(target_os = "windows")]
    let result = process::Command::new("explorer").arg(path).spawn();
    #[cfg(target_os = "macos")]
    let result = process::Command::new("open").arg(path).spawn();
    #[cfg(target_os = "linux")]
    let result = process::Command::new("xdg-open").arg(path).spawn();
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    let result: io::Result<process::Child> = Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "opening directories is unsupported on this platform",
    ));

    result
        .map(|_| ())
        .map_err(|error| InfiltratorError::Io(error.to_string()))
}
