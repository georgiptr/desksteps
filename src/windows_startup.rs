//! Opt-in, current-user Windows sign-in registration through the HKCU Run key, honoring the
//! Task Manager mark under Explorer\StartupApproved\Run. Only normal runs can obtain a
//! [`WindowsStartup`]; preview, smoke, simulator and development runs never touch either key.
use std::{
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
};
use windows::{
    Win32::{
        Foundation::{
            ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_SUCCESS, ERROR_UNSUPPORTED_TYPE,
        },
        System::Registry::{
            HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegDeleteKeyValueW,
            RegGetValueW, RegSetKeyValueW,
        },
    },
    core::{PCWSTR, w},
};

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const APPROVED_KEY: PCWSTR =
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");
const VALUE: PCWSTR = w!("DeskSteps");
/// Windows ignores Run commands longer than this (UTF-16 units, without the NUL).
const MAX_COMMAND: usize = 260;

/// The registry keys used; tests pass a disposable pair instead of the real one.
#[derive(Clone, Copy)]
struct Keys {
    run: PCWSTR,
    approved: PCWSTR,
}
const REAL: Keys = Keys {
    run: RUN_KEY,
    approved: APPROVED_KEY,
};

/// Start with Windows for the running executable.
pub(crate) struct WindowsStartup(());
impl WindowsStartup {
    /// `None` for offline (`--no-bluetooth`) and development runs, so they cannot register.
    pub(crate) fn normal(no_bluetooth: bool, development: bool) -> Option<Self> {
        (!no_bluetooth && !development).then_some(Self(()))
    }
    /// Whether this executable starts with Windows: ours and not disabled in Task Manager.
    pub(crate) fn enabled(&self) -> Result<bool, String> {
        enabled(REAL, &command(&executable()?)?)
    }
    /// Turns the option on or off and returns the state read back afterwards.
    pub(crate) fn configure(&self, enabled: bool) -> Result<bool, String> {
        set(REAL, &command(&executable()?)?, enabled)
    }
}
fn executable() -> Result<PathBuf, String> {
    std::env::current_exe().map_err(|e| e.to_string())
}

/// The quoted absolute executable path, NUL-terminated, without launch flags.
fn command(executable: &Path) -> Result<Vec<u16>, String> {
    let path: Vec<u16> = executable.as_os_str().encode_wide().collect();
    if !executable.is_absolute() || path.iter().any(|c| *c == 0 || *c == b'"' as u16) {
        return Err("Windows startup requires an absolute executable path without quotes".into());
    }
    if path.len() + 2 > MAX_COMMAND {
        return Err(format!(
            "The executable path is too long for Windows startup ({MAX_COMMAND} characters maximum)"
        ));
    }
    Ok(std::iter::once(b'"' as u16)
        .chain(path)
        .chain([b'"' as u16, 0])
        .collect())
}
/// True when a Run value is exactly `command`, ignoring case and trailing NULs.
fn is_ours(value: &[u16], command: &[u16]) -> bool {
    let text = |units: &[u16]| {
        String::from_utf16_lossy(units)
            .trim_end_matches('\0')
            .to_uppercase()
    };
    text(value) == text(command)
}
/// Task Manager disables an entry with an odd first byte; a missing value counts as enabled.
fn disabled_in_task_manager(approved: Option<&[u8]>) -> bool {
    approved
        .and_then(|bytes| bytes.first())
        .is_some_and(|first| first & 1 == 1)
}

/// The Run value, `None` when missing. A value that is not a readable string is returned as
/// an empty placeholder, which is never ours.
fn read(key: PCWSTR) -> Result<Option<Vec<u16>>, String> {
    // Leave ample room to read registrations written by another copy without truncating.
    let mut buffer = vec![0u16; 32_768];
    let mut bytes = (buffer.len() * 2) as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            VALUE,
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    if result == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    if result == ERROR_UNSUPPORTED_TYPE || result == ERROR_MORE_DATA {
        return Ok(Some(Vec::new()));
    }
    result
        .ok()
        .map_err(|e| format!("Cannot read Windows startup: {e}"))?;
    buffer.truncate(bytes as usize / 2);
    Ok(Some(buffer))
}
/// The StartupApproved value, `None` when missing or not readable binary data.
fn read_approved(key: PCWSTR) -> Result<Option<Vec<u8>>, String> {
    let mut buffer = vec![0u8; 256];
    let mut bytes = buffer.len() as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            VALUE,
            RRF_RT_REG_BINARY,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    if result == ERROR_FILE_NOT_FOUND
        || result == ERROR_UNSUPPORTED_TYPE
        || result == ERROR_MORE_DATA
    {
        return Ok(None);
    }
    result
        .ok()
        .map_err(|e| format!("Cannot read the Task Manager startup state: {e}"))?;
    buffer.truncate(bytes as usize);
    Ok(Some(buffer))
}
fn delete(key: PCWSTR) -> Result<(), String> {
    let result = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, VALUE) };
    if result != ERROR_SUCCESS && result != ERROR_FILE_NOT_FOUND {
        return Err(format!(
            "Cannot disable Windows startup: {}",
            result.to_hresult()
        ));
    }
    Ok(())
}
fn enabled(keys: Keys, command: &[u16]) -> Result<bool, String> {
    let ours = read(keys.run)?.is_some_and(|value| is_ours(&value, command));
    Ok(ours && !disabled_in_task_manager(read_approved(keys.approved)?.as_deref()))
}
fn set(keys: Keys, command: &[u16], enabled: bool) -> Result<bool, String> {
    if enabled {
        // Create/update only this current-user value (creating the key when missing),
        // never a service or machine-wide registration. Replaces another copy's entry.
        let result = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                keys.run,
                VALUE,
                REG_SZ.0,
                Some(command.as_ptr().cast()),
                (command.len() * 2) as u32,
            )
        };
        result
            .ok()
            .map_err(|e| format!("Cannot enable Windows startup: {e}"))?;
        // A Task Manager "disabled" mark would silently cancel the new choice.
        delete(keys.approved)?;
    } else if read(keys.run)?.is_some_and(|value| is_ours(&value, command)) {
        // Another copy's registration stays; it is already off for this copy.
        delete(keys.run)?;
        delete(keys.approved)?;
    }
    self::enabled(keys, command)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }
    #[test]
    fn startup_command_quotes_the_exact_executable_without_launch_flags() {
        let path = Path::new("C:\\Apps with spaces\\DeskSteps\\desksteps.exe");
        assert_eq!(
            String::from_utf16_lossy(&command(path).unwrap()),
            "\"C:\\Apps with spaces\\DeskSteps\\desksteps.exe\"\0"
        );
        assert!(command(Path::new("desksteps.exe")).is_err());
        assert!(command(Path::new("C:\\invalid\"path.exe")).is_err());
        assert!(command(Path::new("C:\\invalid\0path.exe")).is_err());
        assert!(command(Path::new(&format!("C:\\{}.exe", "a".repeat(251)))).is_ok());
        assert!(command(Path::new(&format!("C:\\{}.exe", "a".repeat(252)))).is_err());
    }
    #[test]
    fn startup_ownership_ignores_case_and_trailing_nuls_only() {
        let ours = command(Path::new("C:\\Apps\\DeskSteps\\desksteps.exe")).unwrap();
        assert!(is_ours(&ours, &ours));
        assert!(is_ours(
            &wide("\"C:\\APPS\\DESKSTEPS\\DESKSTEPS.EXE\""),
            &ours
        ));
        assert!(is_ours(
            &wide("\"C:\\ПАПКА\\desksteps.exe\""),
            &command(Path::new("C:\\папка\\desksteps.exe")).unwrap()
        ));
        assert!(!is_ours(&wide("C:\\Apps\\DeskSteps\\desksteps.exe"), &ours));
        assert!(!is_ours(
            &wide("\"C:\\Apps\\DeskSteps\\desksteps.exe\" --development"),
            &ours
        ));
        assert!(!is_ours(&[], &ours));
    }
    #[test]
    fn task_manager_disables_with_an_odd_first_byte() {
        assert!(!disabled_in_task_manager(None));
        assert!(!disabled_in_task_manager(Some(&[])));
        assert!(!disabled_in_task_manager(Some(&[2, 0])));
        assert!(!disabled_in_task_manager(Some(&[6, 0])));
        assert!(disabled_in_task_manager(Some(&[3, 0])));
        assert!(disabled_in_task_manager(Some(&[7])));
    }
    #[test]
    fn offline_and_development_runs_cannot_obtain_windows_startup() {
        assert!(WindowsStartup::normal(false, false).is_some());
        assert!(WindowsStartup::normal(true, false).is_none());
        assert!(WindowsStartup::normal(false, true).is_none());
        assert!(WindowsStartup::normal(true, true).is_none());
    }

    /// A unique `HKCU\Software\DeskStepsStartupTest-...` tree, deleted on drop.
    struct TestKeys {
        root: Vec<u16>,
        run: Vec<u16>,
        approved: Vec<u16>,
    }
    impl TestKeys {
        fn new(tag: &str) -> Self {
            let root = format!(
                "Software\\DeskStepsStartupTest-{}-{}-{tag}",
                std::process::id(),
                chrono::Utc::now().timestamp_nanos_opt().unwrap()
            );
            Self {
                run: wide(&format!("{root}\\Run")),
                approved: wide(&format!("{root}\\StartupApproved\\Run")),
                root: wide(&root),
            }
        }
        fn keys(&self) -> Keys {
            Keys {
                run: PCWSTR(self.run.as_ptr()),
                approved: PCWSTR(self.approved.as_ptr()),
            }
        }
        /// Marks the entry the way Task Manager does when the user disables it.
        fn disable_in_task_manager(&self) {
            use windows::Win32::System::Registry::REG_BINARY;
            let data = [3u8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
            unsafe {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    PCWSTR(self.approved.as_ptr()),
                    VALUE,
                    REG_BINARY.0,
                    Some(data.as_ptr().cast()),
                    data.len() as u32,
                )
            }
            .ok()
            .unwrap();
        }
    }
    impl Drop for TestKeys {
        fn drop(&mut self) {
            use windows::Win32::System::Registry::RegDeleteTreeW;
            unsafe {
                let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(self.root.as_ptr()));
            }
        }
    }
    fn first() -> Vec<u16> {
        command(Path::new("C:\\Synthetic Apps\\First\\desksteps.exe")).unwrap()
    }
    fn other() -> Vec<u16> {
        command(Path::new("C:\\Synthetic Apps\\Other\\desksteps.exe")).unwrap()
    }
    #[test]
    fn native_ui_windows_startup_roundtrip_uses_only_a_disposable_registry_key() {
        let t = TestKeys::new("round");
        let keys = t.keys();
        assert!(!enabled(keys, &first()).unwrap(), "missing keys mean off");
        assert!(
            set(keys, &first(), true).unwrap(),
            "creates the missing Run key"
        );
        let upper = wide(
            &String::from_utf16_lossy(&first())
                .trim_end_matches('\0')
                .to_uppercase(),
        );
        assert!(enabled(keys, &upper).unwrap());
        assert!(!enabled(keys, &other()).unwrap());
        assert!(!set(keys, &other(), false).unwrap());
        assert!(enabled(keys, &first()).unwrap(), "another copy leaves ours");
        assert!(!set(keys, &first(), false).unwrap());
        assert!(read(keys.run).unwrap().is_none());
        // Turning on replaces another copy's registration.
        set(keys, &other(), true).unwrap();
        assert!(set(keys, &first(), true).unwrap());
        assert!(!enabled(keys, &other()).unwrap());
        // An invalid subkey fails explicitly rather than reporting success.
        let invalid = wide(&format!(
            "{}\\{}",
            String::from_utf16_lossy(&t.run[..t.run.len() - 1]),
            "x".repeat(300)
        ));
        let bad = Keys {
            run: PCWSTR(invalid.as_ptr()),
            approved: keys.approved,
        };
        assert!(set(bad, &first(), true).is_err());
    }
    #[test]
    fn native_ui_windows_startup_honors_the_task_manager_mark() {
        let t = TestKeys::new("approved");
        let keys = t.keys();
        set(keys, &first(), true).unwrap();
        t.disable_in_task_manager();
        assert!(!enabled(keys, &first()).unwrap());
        assert!(
            set(keys, &first(), true).unwrap(),
            "turning on clears the mark"
        );
        assert!(read_approved(keys.approved).unwrap().is_none());
        t.disable_in_task_manager();
        assert!(!set(keys, &first(), false).unwrap());
        assert!(read(keys.run).unwrap().is_none());
        assert!(
            read_approved(keys.approved).unwrap().is_none(),
            "off removes both"
        );
        // Turning off another copy's registration keeps its mark too.
        set(keys, &other(), true).unwrap();
        t.disable_in_task_manager();
        set(keys, &first(), false).unwrap();
        assert!(read_approved(keys.approved).unwrap().is_some());
    }
}
