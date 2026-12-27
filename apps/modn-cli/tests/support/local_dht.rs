#![allow(
    dead_code,
    reason = "each test module uses a different subset of this fixture"
)]

use mainline::{RequestFilter, RequestSpecific, ServerSettings};
use std::net::{Ipv4Addr, SocketAddrV4};
use std::ops::Range;
use std::sync::{Arc, Mutex};

pub const NODES: usize = 10;
pub const DEAD_NODE: &str = "127.0.0.1:9";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lost {
    Lookup,
    Store,
}

#[derive(Clone, Debug, Default)]
struct Losses(Arc<Mutex<Vec<Lost>>>);

impl RequestFilter for Losses {
    fn allow_request(&self, request: &RequestSpecific, _from: SocketAddrV4) -> bool {
        // Mainline does not export the request type, only its debug text.
        let text = format!("{:?}", request.request_type);
        let kind = match text.split('(').next() {
            Some("GetValue") => Lost::Lookup,
            Some("Put") => Lost::Store,
            _ => return true,
        };
        let mut losses = self.0.lock().expect("losses");
        let Some(index) = losses.iter().position(|lost| *lost == kind) else {
            return true;
        };
        losses.remove(index);
        false
    }
}

pub struct LocalDht {
    nodes: Vec<mainline::Dht>,
    losses: Vec<Losses>,
    pub bootstrap: String,
}

impl LocalDht {
    // A Mainline node without a bootstrap address adds every client to its
    // routing table and hands that client out as a node. A client never
    // answers, so each lookup then waits for the full request timeout.
    // `mainline::Testnet` builds such nodes. The first node here gets a dead
    // bootstrap address instead of none.
    pub fn start() -> Self {
        let mut known = vec![DEAD_NODE.to_owned()];
        let mut nodes = Vec::with_capacity(NODES);
        let mut losses = Vec::with_capacity(NODES);
        for _ in 0..NODES {
            let lost = Losses::default();
            let node = mainline::Dht::builder()
                .server_mode()
                .server_settings(ServerSettings {
                    filter: Box::new(lost.clone()),
                    ..ServerSettings::default()
                })
                .bind_address(Ipv4Addr::LOCALHOST)
                .port(0)
                .bootstrap(&known)
                .build()
                .expect("local DHT node");
            known.push(address(&node));
            nodes.push(node);
            losses.push(lost);
        }
        Self {
            nodes,
            losses,
            bootstrap: known[1..].join(","),
        }
    }

    pub fn lose_next(&self, lost: Lost, nodes: Range<usize>) {
        for losses in &self.losses[nodes] {
            losses.0.lock().expect("losses").push(lost);
        }
    }

    // Only some nodes: a packet can also get lost for real, and then a node
    // never sees the request that it was told to lose.
    pub fn a_node_lost_all(&self) -> bool {
        self.losses
            .iter()
            .any(|losses| losses.0.lock().expect("losses").is_empty())
    }

    #[expect(deprecated, reason = "the async call needs a runtime in every test")]
    pub fn known_to_nodes(&self) -> Vec<String> {
        self.nodes
            .iter()
            .flat_map(mainline::Dht::to_bootstrap)
            .collect()
    }

    pub fn addresses(&self) -> Vec<String> {
        self.bootstrap.split(',').map(str::to_owned).collect()
    }
}

#[expect(deprecated, reason = "the async call needs a runtime in every test")]
fn address(node: &mainline::Dht) -> String {
    node.info().local_addr().to_string()
}
