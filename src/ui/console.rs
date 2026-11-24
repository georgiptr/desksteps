//! Plain-text output for informational flags in the GUI-subsystem release build.
use std::io::Write;
use windows::Win32::System::Console::{
    ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE,
};

/// Writes one line to redirected output or the launching console. Returns
/// false when the process has neither, so the caller can choose a fallback.
pub(crate) fn print_line(text: &str) -> bool {
    // A pipe or file handle is inherited even by a GUI-subsystem process.
    let inherited = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) }
        .is_ok_and(|handle| !handle.is_invalid() && !handle.0.is_null());
    if !inherited && unsafe { AttachConsole(ATTACH_PARENT_PROCESS) }.is_err() {
        return false;
    }
    let mut out = std::io::stdout().lock();
    writeln!(out, "{text}").and_then(|()| out.flush()).is_ok()
}
