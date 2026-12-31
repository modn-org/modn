use gtk::glib::prelude::ToVariant;
use gtk::prelude::GtkSettingsExt;
use std::sync::mpsc;
use std::time::Duration;

const ANSWER_LIMIT: Duration = Duration::from_secs(2);
const PORTAL_LIMIT: Duration = Duration::from_millis(500);

// GTK answers on the main thread only.
fn on_main_thread<T: Send + 'static>(ask: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    if !gtk::is_initialized() {
        return None;
    }
    let (sender, receiver) = mpsc::channel();
    gtk::glib::MainContext::default().invoke(move || {
        let _ = sender.send(ask());
    });
    receiver.recv_timeout(ANSWER_LIMIT).ok()
}

// The connection to a bus that does not answer has no time limit of its own.
fn portal_color_scheme() -> Option<u32> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || sender.send(ask_portal_color_scheme()));
    receiver.recv_timeout(PORTAL_LIMIT).ok().flatten()
}

fn ask_portal_color_scheme() -> Option<u32> {
    let bus = gtk::gio::bus_get_sync(gtk::gio::BusType::Session, gtk::gio::Cancellable::NONE);
    let answer = bus.ok()?.call_sync(
        Some("org.freedesktop.portal.Desktop"),
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.Settings",
        "Read",
        Some(&("org.freedesktop.appearance", "color-scheme").to_variant()),
        None,
        gtk::gio::DBusCallFlags::NONE,
        PORTAL_LIMIT.as_millis().try_into().ok()?,
        gtk::gio::Cancellable::NONE,
    );
    let mut value = answer.ok()?.try_child_value(0)?;
    while let Some(inner) = value.as_variant() {
        value = inner;
    }
    value.get()
}

pub(crate) fn system_is_dark() -> bool {
    // The portal answers 1 for dark, 2 for light and 0 for no preference.
    match portal_color_scheme() {
        Some(1) => true,
        Some(2) => false,
        _ => gtk_is_dark(),
    }
}

fn gtk_is_dark() -> bool {
    on_main_thread(|| {
        gtk::Settings::default().is_some_and(|settings| {
            settings.is_gtk_application_prefer_dark_theme()
                || settings
                    .gtk_theme_name()
                    .is_some_and(|name| name.to_lowercase().ends_with("-dark"))
        })
    })
    .unwrap_or(false)
}

#[cfg(not(feature = "verification"))]
pub(crate) fn open_folder(folder: &std::path::Path) -> Result<(), ()> {
    open(folder.as_os_str())
}

#[cfg(not(feature = "verification"))]
pub(crate) fn open_address(url: &str) -> Result<(), ()> {
    open(url.as_ref())
}

#[cfg(not(feature = "verification"))]
fn open(target: &std::ffi::OsStr) -> Result<(), ()> {
    let mut child = std::process::Command::new("xdg-open")
        .arg(target)
        .spawn()
        .map_err(drop)?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(not(feature = "verification"))]
pub(crate) fn copy_text(text: &str) -> Result<(), ()> {
    let text = text.to_owned();
    on_main_thread(move || {
        let clipboard = gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD);
        clipboard.set_text(&text);
        clipboard.store();
    })
    .ok_or(())
}
