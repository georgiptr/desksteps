//! Native UI tests run on a private desktop, so their windows never reach the user's screen.
use std::sync::OnceLock;
use windows::{
    Win32::{
        Foundation::GENERIC_ALL,
        System::{
            StationsAndDesktops::{
                CreateDesktopW, DESKTOP_CONTROL_FLAGS, GetThreadDesktop, HDESK, SetThreadDesktop,
            },
            Threading::GetCurrentThreadId,
        },
    },
    core::w,
};

/// Moves the calling test thread to the private desktop before it creates any window.
pub(crate) fn hidden_desktop() {
    static DESKTOP: OnceLock<usize> = OnceLock::new();
    let desktop = HDESK(*DESKTOP.get_or_init(|| unsafe {
        // The handle stays open for the life of the test process.
        CreateDesktopW(
            w!("DeskStepsTests"),
            None,
            None,
            DESKTOP_CONTROL_FLAGS(0),
            GENERIC_ALL.0,
            None,
        )
        .expect("Cannot create the private test desktop")
        .0 as usize
    }) as _);
    unsafe {
        if GetThreadDesktop(GetCurrentThreadId()).is_ok_and(|current| current == desktop) {
            return;
        }
        SetThreadDesktop(desktop)
            .expect("A native UI test must move to the private desktop before creating windows");
    }
}
