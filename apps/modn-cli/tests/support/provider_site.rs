#![allow(
    dead_code,
    reason = "each integration test module uses a different subset of this server"
)]
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

type Answers = Arc<Mutex<BTreeMap<String, (u16, Vec<u8>)>>>;

// A local server that has every provider host as the first part of its paths.
pub struct Site {
    pub address: String,
    answers: Answers,
    requests: Arc<Mutex<Vec<Vec<String>>>>,
}

impl Site {
    pub fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("listener");
        let site = Self {
            address: format!("http://{}", listener.local_addr().expect("address")),
            answers: Arc::default(),
            requests: Arc::default(),
        };
        let (answers, requests) = (Arc::clone(&site.answers), Arc::clone(&site.requests));
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                answer(stream, &answers, &requests);
            }
        });
        site
    }

    pub fn set(&self, path: &str, status: u16, body: Vec<u8>) {
        let mut answers = self.answers.lock().expect("answers");
        answers.insert(path.to_owned(), (status, body));
    }

    pub fn json(&self, path: &str, value: &Value) {
        self.set(path, 200, value.to_string().into_bytes());
    }

    pub fn requests(&self) -> Vec<Vec<String>> {
        self.requests.lock().expect("requests").clone()
    }
}

fn answer(stream: TcpStream, answers: &Answers, requests: &Mutex<Vec<Vec<String>>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let mut head = Vec::new();
    for line in BufReader::new(&stream).lines() {
        match line {
            Ok(line) if !line.is_empty() => head.push(line),
            _ => break,
        }
    }
    let Some(path) = head.first().and_then(|line| line.split(' ').nth(1)) else {
        return;
    };
    let (status, body) = answers
        .lock()
        .expect("answers")
        .get(path)
        .cloned()
        .unwrap_or((404, b"{}".to_vec()));
    requests.lock().expect("requests").push(head);
    let mut stream = &stream;
    let _ = write!(
        stream,
        "HTTP/1.1 {status} Answer\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(&body);
}
