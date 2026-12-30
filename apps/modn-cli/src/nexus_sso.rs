// `modn auth nexus login`: sign in to Nexus Mods with single sign-on.
//
// Nexus Mods SSO protocol 2 (github.com/Nexus-Mods/sso-integration-demo):
// the client opens a WebSocket to the SSO service and sends a request ID.
// The service answers with a connection token, the user approves the request
// at `https://www.nexusmods.com/sso?id=<id>&application=<slug>`, and the
// service then sends the account's API key. After a dropped connection, the
// client reconnects with the same ID and the connection token.

use anyhow::Result;
use modn_core::acquisition::NexusApiKey;
use modn_core::error::{coded, ErrorCode};
use modn_core::progress::{OperationControl, ProgressEvent};
use serde::Deserialize;
use std::io;
use std::net::TcpStream;
use std::time::{Duration, Instant};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

pub(super) const SSO_ENDPOINT: &str = "wss://sso.nexusmods.com";
const AUTHORIZE_PAGE: &str = "https://www.nexusmods.com/sso";
const PROTOCOL: u32 = 2;
const RECONNECTS: u32 = 3;
const POLL: Duration = Duration::from_millis(250);
pub(super) const HEARTBEAT: Duration = Duration::from_secs(15);

pub(super) struct SignIn<'a> {
    pub(super) endpoint: &'a str,
    pub(super) application: &'a str,
    pub(super) heartbeat: Duration,
    pub(super) timeout: Duration,
}

#[derive(Deserialize)]
struct Reply {
    success: bool,
    #[serde(default)]
    data: Option<ReplyData>,
    #[serde(default)]
    error: Option<String>,
}

#[derive(Deserialize, Default)]
struct ReplyData {
    #[serde(default)]
    connection_token: Option<String>,
    #[serde(default)]
    api_key: Option<String>,
}

type Socket = WebSocket<MaybeTlsStream<TcpStream>>;

impl SignIn<'_> {
    #[cfg(test)]
    pub(super) fn run(&self, open: &mut dyn FnMut(&str)) -> Result<NexusApiKey> {
        self.run_with_control(open, &OperationControl::default())
    }

    pub(super) fn run_with_control(
        &self,
        open: &mut dyn FnMut(&str),
        control: &OperationControl,
    ) -> Result<NexusApiKey> {
        validate_application(self.application)?;
        control.begin()?;
        let id = uuid::Uuid::new_v4().to_string();
        let deadline = Instant::now() + self.timeout;
        let mut token: Option<String> = None;
        let mut reconnects = 0;
        loop {
            control.checkpoint()?;
            let mut socket = self.connect(&id, token.as_deref())?;
            match self.listen(&mut socket, &id, &mut token, deadline, open, control)? {
                Some(key) => {
                    socket.close(None).ok();
                    return Ok(key);
                }
                None if token.is_some() && reconnects < RECONNECTS => reconnects += 1,
                None => {
                    return Err(coded(
                        ErrorCode::NexusSsoUnavailable,
                        "the Nexus Mods SSO service closed the connection",
                    ))
                }
            }
        }
    }

    fn connect(&self, id: &str, token: Option<&str>) -> Result<Socket> {
        let (mut socket, _) = tungstenite::connect(self.endpoint).map_err(|error| {
            coded(
                ErrorCode::NexusSsoUnavailable,
                format!("cannot reach the Nexus Mods SSO service: {error}"),
            )
        })?;
        if let Some(stream) = tcp(socket.get_mut()) {
            stream.set_read_timeout(Some(POLL)).map_err(unavailable)?;
        }
        let request = serde_json::json!({"id": id, "token": token, "protocol": PROTOCOL});
        socket
            .send(Message::text(request.to_string()))
            .map_err(unavailable)?;
        Ok(socket)
    }

    fn listen(
        &self,
        socket: &mut Socket,
        id: &str,
        token: &mut Option<String>,
        deadline: Instant,
        open: &mut dyn FnMut(&str),
        control: &OperationControl,
    ) -> Result<Option<NexusApiKey>> {
        let mut reported = Instant::now();
        loop {
            control.checkpoint()?;
            if reported.elapsed() >= self.heartbeat {
                control.report(&ProgressEvent::Resolve);
                reported = Instant::now();
            }
            if Instant::now() >= deadline {
                return Err(coded(
                    ErrorCode::NexusSsoTimeout,
                    format!(
                        "nobody approved the Nexus Mods sign-in within {} seconds",
                        self.timeout.as_secs()
                    ),
                ));
            }
            let text = match socket.read() {
                Ok(Message::Text(text)) => text,
                Ok(Message::Close(_)) => return Ok(None),
                Ok(_) => continue,
                Err(tungstenite::Error::Io(error)) if is_poll_timeout(&error) => continue,
                Err(
                    tungstenite::Error::ConnectionClosed
                    | tungstenite::Error::AlreadyClosed
                    | tungstenite::Error::Io(_)
                    | tungstenite::Error::Protocol(_),
                ) => return Ok(None),
                Err(error) => return Err(unavailable(error)),
            };
            let reply: Reply = serde_json::from_str(text.as_str()).map_err(|_| {
                coded(
                    ErrorCode::NexusSsoRejected,
                    "the Nexus Mods SSO service sent a reply that Modn cannot read",
                )
            })?;
            if !reply.success {
                let reason = reply.error.unwrap_or_else(|| "no reason given".to_owned());
                return Err(coded(
                    ErrorCode::NexusSsoRejected,
                    format!("Nexus Mods refused the sign-in: {}", printable(&reason)),
                ));
            }
            let data = reply.data.unwrap_or_default();
            if let Some(key) = data.api_key {
                return NexusApiKey::new(&key).map(Some).map_err(|_| {
                    coded(
                        ErrorCode::NexusSsoRejected,
                        "Nexus Mods sent an API key that is not valid",
                    )
                });
            }
            if let Some(connection) = data.connection_token {
                if token.is_none() {
                    open(&self.approval_page(id));
                }
                *token = Some(connection);
            }
        }
    }

    fn approval_page(&self, id: &str) -> String {
        format!("{AUTHORIZE_PAGE}?id={id}&application={}", self.application)
    }
}

fn tcp(stream: &mut MaybeTlsStream<TcpStream>) -> Option<&mut TcpStream> {
    match stream {
        MaybeTlsStream::Plain(stream) => Some(stream),
        MaybeTlsStream::Rustls(stream) => Some(stream.get_mut()),
        _ => None,
    }
}

fn is_poll_timeout(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
    )
}

fn unavailable(error: impl std::fmt::Display) -> anyhow::Error {
    coded(
        ErrorCode::NexusSsoUnavailable,
        format!("the Nexus Mods SSO connection failed: {error}"),
    )
}

fn printable(text: &str) -> String {
    text.chars()
        .filter(|character| !character.is_control())
        .take(200)
        .collect()
}

fn validate_application(slug: &str) -> Result<()> {
    let valid = (1..=64).contains(&slug.len())
        && slug
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
    if !valid {
        return Err(coded(
            ErrorCode::InvalidArguments,
            "the Nexus application slug must be 1 to 64 lowercase letters, digits or hyphens",
        ));
    }
    Ok(())
}

pub(super) fn open_in_browser(url: &str) {
    #[cfg(windows)]
    let result = std::process::Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn();
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let result = std::process::Command::new("xdg-open").arg(url).spawn();
    if let Err(error) = result {
        eprintln!("Modn could not open a browser ({error}); open the page yourself.");
    }
}

#[cfg(test)]
mod tests;
