use super::fetch_all;
use crate::batch::PARALLEL_DOWNLOADS;
use modn_core::acquisition::{FetchError, SourceBody, SourcePolicy, SourceTransport};
use modn_core::buckets::Media;
use modn_core::error::{code_of, ErrorCode};
use modn_core::media::MediaCache;
use modn_core::progress::{CancellationToken, OperationControl};
use std::io::Cursor;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

const LONG: Duration = Duration::from_secs(60);

fn png(name: &str) -> Vec<u8> {
    [b"\x89PNG\r\n\x1a\n".as_slice(), name.as_bytes()].concat()
}

fn media(name: &str, bytes: &[u8]) -> Option<Media> {
    Some(Media::new(
        format!("https://example.com/{name}"),
        blake3::hash(bytes).to_hex().to_string(),
        bytes.len() as u64,
    ))
}

struct Host;

impl SourceTransport for Host {
    fn open(&self, url: &str, _policy: &SourcePolicy) -> Result<SourceBody, FetchError> {
        let name = url.rsplit('/').next().unwrap_or_default();
        if name == "offline" {
            return Err(FetchError::Http(503));
        }
        Ok(SourceBody::new(Box::new(Cursor::new(png(name))), None))
    }
}

#[test]
fn one_failed_image_leaves_the_others() {
    let folder = tempfile::tempdir().expect("cache");
    let cache = MediaCache::new(folder.path());
    let images = fetch_all(
        vec![
            media("first", &png("first")),
            media("offline", &png("offline")),
            None,
            media("changed", &png("altered")),
            media("last", &png("last")),
        ],
        &cache,
        Host,
        LONG,
        &OperationControl::default(),
        None,
    )
    .expect("a batch");
    let codes: Vec<Option<Option<ErrorCode>>> = images
        .iter()
        .map(|image| {
            image
                .as_ref()
                .map(|image| image.as_ref().err().and_then(code_of))
        })
        .collect();
    assert_eq!(codes[0], Some(None));
    assert_eq!(codes[1], Some(Some(ErrorCode::DownloadFailed)));
    assert_eq!(codes[2], None, "a mod without media has no result");
    assert_eq!(codes[3], Some(Some(ErrorCode::DigestMismatch)));
    assert_eq!(codes[4], Some(None));
}

struct Gate {
    entered: Mutex<mpsc::Sender<()>>,
    release: Mutex<mpsc::Receiver<()>>,
    opened: Arc<AtomicUsize>,
}

impl SourceTransport for Gate {
    fn open(&self, _url: &str, _policy: &SourcePolicy) -> Result<SourceBody, FetchError> {
        self.opened.fetch_add(1, Ordering::SeqCst);
        let _ = self.entered.lock().expect("sender").send(());
        let _ = self.release.lock().expect("receiver").recv();
        Err(FetchError::Timeout)
    }
}

struct GateHandle {
    entered: mpsc::Receiver<()>,
    _release: mpsc::Sender<()>,
    opened: Arc<AtomicUsize>,
}

fn gate() -> (Gate, GateHandle) {
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let opened = Arc::new(AtomicUsize::new(0));
    let gate = Gate {
        entered: Mutex::new(entered_tx),
        release: Mutex::new(release_rx),
        opened: Arc::clone(&opened),
    };
    let handle = GateHandle {
        entered: entered_rx,
        _release: release_tx,
        opened,
    };
    (gate, handle)
}

#[test]
fn a_cancelled_batch_stops_while_its_downloads_hang() {
    let folder = tempfile::tempdir().expect("cache");
    let cache = MediaCache::new(folder.path());
    let (transport, handle) = gate();
    let token = CancellationToken::new();
    let control = OperationControl::new(token.clone(), |_| {});
    let wanted = (0..PARALLEL_DOWNLOADS * 3)
        .map(|index| media("hang", &png(&index.to_string())))
        .collect();
    let batch =
        std::thread::spawn(move || fetch_all(wanted, &cache, transport, LONG, &control, None));
    for _ in 0..PARALLEL_DOWNLOADS {
        handle
            .entered
            .recv_timeout(LONG)
            .expect("a started download");
    }
    token.cancel();
    let error = batch
        .join()
        .expect("batch thread")
        .expect_err("a cancelled batch");
    assert_eq!(code_of(&error), Some(ErrorCode::Cancelled));
    assert_eq!(
        handle.opened.load(Ordering::SeqCst),
        PARALLEL_DOWNLOADS,
        "no more downloads run than the limit allows"
    );
}

#[test]
fn a_hanging_host_ends_with_the_batch_time() {
    let folder = tempfile::tempdir().expect("cache");
    let cache = MediaCache::new(folder.path());
    let (transport, _handle) = gate();
    let images = fetch_all(
        vec![media("hang", &png("hang"))],
        &cache,
        transport,
        Duration::from_millis(100),
        &OperationControl::default(),
        None,
    )
    .expect("a batch");
    let error = images[0]
        .as_ref()
        .expect("a result")
        .as_ref()
        .expect_err("an unfinished download");
    assert_eq!(code_of(error), Some(ErrorCode::DownloadFailed));
}
