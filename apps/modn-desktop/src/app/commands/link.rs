use crate::app::error::CommandError;

const LENGTH_LIMIT: usize = 2048;

// The address goes to the Windows protocol handler, so another scheme could
// start a program.
fn is_web_address(url: &str) -> bool {
    url.len() <= LENGTH_LIMIT
        && url
            .bytes()
            .all(|byte| byte.is_ascii_graphic() && !matches!(byte, b'"' | b'\\'))
        && url.strip_prefix("https://").is_some_and(names_a_host)
}

fn names_a_host(rest: &str) -> bool {
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    host.starts_with(|first: char| first.is_ascii_alphanumeric()) && !host.contains('@')
}

pub(super) fn open(url: &str) -> Result<(), CommandError> {
    if !is_web_address(url) {
        return Err(CommandError::link_open_failed());
    }
    launch(url).map_err(|()| CommandError::link_open_failed())
}

#[cfg(feature = "verification")]
fn launch(url: &str) -> Result<(), ()> {
    super::library::file_sink(std::env::var_os("MODN_VERIFY_OPEN_FILE"), url)
}

#[cfg(not(feature = "verification"))]
fn launch(url: &str) -> Result<(), ()> {
    std::process::Command::new("rundll32.exe")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn()
        .map(drop)
        .map_err(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_plain_https_address_opens() {
        for url in [
            "https://github.com/ethangreen-dev/lovely-injector",
            "https://example.com/a?b=c,d&e=%20#f",
            "https://example.com/@ana?mail=a@example.com",
        ] {
            assert!(is_web_address(url), "{url}");
        }
        for url in [
            "",
            "https://",
            "https:///etc",
            "http://example.com",
            "HTTPS://example.com",
            "file:///C:/Windows/System32/calc.exe",
            "C:\\Windows\\System32\\calc.exe",
            "https://example.com/a b",
            "https://example.com/\" calc",
            "https://example.com/\n",
            "https://example.com@evil.example/",
            "https://example.com:x@evil.example",
            "https://evil.example\\@example.com/",
        ] {
            assert!(!is_web_address(url), "{url}");
        }
        let long = format!("https://example.com/{}", "a".repeat(LENGTH_LIMIT));
        assert!(!is_web_address(&long));
    }
}
