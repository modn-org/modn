#![allow(
    dead_code,
    reason = "each integration test module uses a different subset of this fixture"
)]
//! A mocked GitHub releases API for pack publish and import tests.

use serde_json::json;
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

/// The assets of each release, keyed by `owner/repo@tag`.
pub type Releases = Arc<Mutex<BTreeMap<String, BTreeMap<String, Vec<u8>>>>>;

pub struct GitHubMock {
    pub address: String,
    pub releases: Releases,
    pub authorizations: Arc<Mutex<Vec<String>>>,
    shutdown: Arc<AtomicBool>,
}

impl GitHubMock {
    pub fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("mock listener");
        listener.set_nonblocking(true).expect("nonblocking");
        let address = format!("http://{}", listener.local_addr().expect("address"));
        let releases: Releases = Arc::default();
        let authorizations = Arc::new(Mutex::new(Vec::new()));
        let shutdown = Arc::new(AtomicBool::new(false));
        {
            let releases = Arc::clone(&releases);
            let authorizations = Arc::clone(&authorizations);
            let shutdown = Arc::clone(&shutdown);
            let address = address.clone();
            thread::spawn(move || {
                let tags: Arc<Mutex<BTreeMap<String, String>>> = Arc::default();
                while !shutdown.load(Ordering::SeqCst) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            serve(stream, &address, &releases, &authorizations, &tags)
                        }
                        Err(_) => thread::sleep(Duration::from_millis(5)),
                    }
                }
            });
        }
        Self {
            address,
            releases,
            authorizations,
            shutdown,
        }
    }

    pub fn assets(&self, release: &str) -> Vec<String> {
        self.releases
            .lock()
            .expect("releases")
            .get(release)
            .map(|assets| assets.keys().cloned().collect())
            .unwrap_or_default()
    }
}

impl Drop for GitHubMock {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
    }
}

fn serve(
    mut stream: TcpStream,
    address: &str,
    releases: &Releases,
    authorizations: &Mutex<Vec<String>>,
    tags: &Mutex<BTreeMap<String, String>>,
) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 8192];
    let header_end = loop {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(read) => buffer.extend_from_slice(&chunk[..read]),
        }
        if let Some(end) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
            break end + 4;
        }
    };
    let head = String::from_utf8_lossy(&buffer[..header_end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut request = lines.next().unwrap_or_default().split(' ');
    let method = request.next().unwrap_or_default().to_owned();
    let target = request.next().unwrap_or_default().to_owned();
    let mut length = 0;
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            match name.trim().to_ascii_lowercase().as_str() {
                "content-length" => length = value.trim().parse().unwrap_or(0),
                "authorization" => authorizations
                    .lock()
                    .expect("authorizations")
                    .push(value.trim().to_owned()),
                _ => {}
            }
        }
    }
    let mut body = buffer[header_end..].to_vec();
    while body.len() < length {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(read) => body.extend_from_slice(&chunk[..read]),
        }
    }
    let (status, response) = route(&method, &target, &body, address, releases, tags);
    let _ = write!(
        stream,
        "HTTP/1.1 {status} OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        response.len()
    );
    let _ = stream.write_all(&response);
}

fn route(
    method: &str,
    target: &str,
    body: &[u8],
    address: &str,
    releases: &Releases,
    tags: &Mutex<BTreeMap<String, String>>,
) -> (u16, Vec<u8>) {
    let parts: Vec<&str> = target.trim_start_matches('/').split('/').collect();
    match (method, parts.as_slice()) {
        ("POST", ["repos", owner, repo, "releases"]) => {
            let request: serde_json::Value = serde_json::from_slice(body).expect("release JSON");
            let tag = request["tag_name"].as_str().expect("tag").to_owned();
            let release = format!("{owner}/{repo}@{tag}");
            let id = {
                let mut tags = tags.lock().expect("tags");
                let id = tags.len().to_string();
                tags.insert(id.clone(), release.clone());
                id
            };
            releases
                .lock()
                .expect("releases")
                .insert(release, BTreeMap::new());
            let upload = format!("{address}/uploads/{id}{{?name,label}}");
            (201, json!({"upload_url": upload}).to_string().into_bytes())
        }
        ("POST", ["uploads", rest]) => {
            let (id, name) = rest.split_once("?name=").expect("asset name");
            let release = tags.lock().expect("tags")[id].clone();
            releases
                .lock()
                .expect("releases")
                .get_mut(&release)
                .expect("release")
                .insert(name.to_owned(), body.to_vec());
            (201, b"{}".to_vec())
        }
        ("GET", ["repos", owner, repo, "releases", "tags", tag]) => {
            let release = format!("{owner}/{repo}@{tag}");
            match releases.lock().expect("releases").get(&release) {
                Some(assets) => {
                    let assets: Vec<_> = assets
                        .keys()
                        .map(|name| {
                            json!({
                                "name": name,
                                "browser_download_url": format!("{address}/download/{release}/{name}"),
                            })
                        })
                        .collect();
                    let upload = format!("{address}/uploads/none");
                    (
                        200,
                        json!({"upload_url": upload, "assets": assets})
                            .to_string()
                            .into_bytes(),
                    )
                }
                None => (404, b"{}".to_vec()),
            }
        }
        ("GET", ["download", owner, release, name]) => {
            let release = format!("{owner}/{release}");
            match releases
                .lock()
                .expect("releases")
                .get(&release)
                .and_then(|assets| assets.get(*name))
            {
                Some(bytes) => (200, bytes.clone()),
                None => (404, Vec::new()),
            }
        }
        _ => (404, b"{}".to_vec()),
    }
}
