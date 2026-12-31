use windows_registry::CURRENT_USER;

const PERSONALIZE_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
const LIGHT_MODE_VALUE: &str = "AppsUseLightTheme";

pub(crate) fn system_is_dark() -> bool {
    CURRENT_USER
        .open(PERSONALIZE_KEY)
        .ok()
        .and_then(|key| key.get_u32(LIGHT_MODE_VALUE).ok())
        .is_some_and(|value| value == 0)
}

#[cfg(not(feature = "verification"))]
pub(crate) fn open_folder(folder: &std::path::Path) -> Result<(), ()> {
    start(std::process::Command::new("explorer.exe").arg(folder))
}

#[cfg(not(feature = "verification"))]
pub(crate) fn open_address(url: &str) -> Result<(), ()> {
    start(std::process::Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", url]))
}

#[cfg(not(feature = "verification"))]
fn start(command: &mut std::process::Command) -> Result<(), ()> {
    command.spawn().map(drop).map_err(drop)
}

#[cfg(not(feature = "verification"))]
pub(crate) fn copy_text(text: &str) -> Result<(), ()> {
    clipboard_win::set_clipboard_string(text).map_err(|_| ())
}

// A verification build writes the clipboard text to a file.
#[cfg(feature = "verification")]
use clipboard_win as _;
