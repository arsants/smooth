//! Read the input language of the foreground window without touching its input.
use crate::util::text;
use windows::Win32::Foundation::HWND;
use windows::Win32::Globalization::{GetLocaleInfoW, LOCALE_SISO639LANGNAME, LOCALE_SLOCALIZEDDISPLAYNAME};
use windows::Win32::UI::Input::Ime::ImmGetDefaultIMEWnd;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayout, GetKeyboardLayoutList};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId, GUITHREADINFO};

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Language(u16);

#[derive(PartialEq, Eq)]
pub struct Label {
    pub code: String,
    pub name: String,
}

pub fn multiple() -> bool {
    // Count handles so two layouts of the same language still count as two.
    unsafe { GetKeyboardLayoutList(None) > 1 }
}

pub fn active() -> Option<Language> {
    let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    // For a hosted app, the frame and the focused control may belong to different threads.
    if unsafe { GetGUIThreadInfo(0, &mut info) }.is_ok() {
        if let Some(language) = for_window(info.hwndFocus) {
            return Some(language);
        }
    }
    let front = unsafe { GetForegroundWindow() };
    if front.is_invalid() {
        return None;
    }
    // A legacy console may need the input thread of its default IME window.
    for_window(front).or_else(|| for_window(unsafe { ImmGetDefaultIMEWnd(front) }))
}

fn for_window(window: HWND) -> Option<Language> {
    if window.is_invalid() {
        return None;
    }
    let thread = unsafe { GetWindowThreadProcessId(window, None) };
    if thread == 0 {
        return None;
    }
    let layout = unsafe { GetKeyboardLayout(thread) };
    // The low word is the language ID. A thread lookup failure must never read our own layout.
    (!layout.is_invalid()).then_some(Language(layout.0 as usize as u16))
}

impl Language {
    pub fn label(self) -> Option<Label> {
        let code = self.locale(LOCALE_SISO639LANGNAME).to_ascii_uppercase();
        if !(2..=3).contains(&code.len()) || !code.bytes().all(|c| c.is_ascii_uppercase()) {
            return None;
        }
        let name = self.locale(LOCALE_SLOCALIZEDDISPLAYNAME);
        Some(Label { code, name })
    }

    fn locale(self, kind: u32) -> String {
        let mut buf = [0; 128];
        if unsafe { GetLocaleInfoW(u32::from(self.0), kind, Some(&mut buf)) } > 0 {
            text(&buf)
        } else {
            String::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_use_two_or_three_letter_language_codes() {
        for (id, code) in [(0x0409, "EN"), (0x0419, "RU"), (0x0401, "AR"), (0x045a, "SYR")] {
            let label = Language(id).label().unwrap();
            assert_eq!(label.code, code);
            assert!(!label.name.is_empty());
        }
    }

    #[test]
    fn a_missing_window_does_not_read_the_shell_threads_layout() {
        assert!(for_window(HWND::default()).is_none());
    }
}
