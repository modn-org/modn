use super::*;
use crate::local_dht::{LocalDht, Lost, DEAD_NODE, NODES};
use modn_core::seeding::unix;
use std::future::Future;
use std::time::SystemTime;

const PIN: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

fn block<T>(future: impl Future<Output = T>) -> T {
    crate::pack::peer::runtime()
        .expect("runtime")
        .block_on(future)
}

async fn directory(dht: &LocalDht) -> PinDirectory {
    PinDirectory::with_bootstrap(Some(dht.addresses()))
        .await
        .expect("directory")
}

fn seeder(byte: u8, announced: u64) -> Seeder {
    Seeder {
        endpoint: [byte; 32],
        announced,
        addr: Some(SocketAddrV4::new(
            Ipv4Addr::LOCALHOST,
            4000 + u16::from(byte),
        )),
    }
}

#[test]
fn an_announced_seeder_is_found_by_pin_from_another_node() {
    let dht = LocalDht::start();
    let now = unix(SystemTime::now());

    let found = block(async {
        let first = directory(&dht).await;
        first
            .announce(PIN, &seeder(1, now))
            .await
            .expect("announce");
        let second = directory(&dht).await;
        second
            .announce(PIN, &seeder(2, now))
            .await
            .expect("announce");
        let other = PIN.replace("00", "11");
        let reader = directory(&dht).await;
        assert!(reader.lookup(&other, now).await.expect("lookup").is_empty());
        reader.lookup(PIN, now).await.expect("lookup")
    });

    let mut endpoints: Vec<u8> = found.iter().map(|seeder| seeder.endpoint[0]).collect();
    endpoints.sort_unstable();
    assert_eq!(endpoints, vec![1, 2]);
    assert_eq!(found[0].addr, seeder(found[0].endpoint[0], now).addr);
}

fn announced_despite(lost: Lost) {
    let dht = LocalDht::start();
    let now = unix(SystemTime::now());

    let found = block(async {
        let directory = directory(&dht).await;
        dht.lose_next(lost, 0..NODES);
        directory
            .announce(PIN, &seeder(1, now))
            .await
            .expect("announce");
        assert!(dht.a_node_lost_all());
        directory.lookup(PIN, now).await.expect("lookup")
    });

    assert_eq!(found, vec![seeder(1, now)]);
}

#[test]
fn a_lost_store_is_repeated() {
    announced_despite(Lost::Store);
}

#[test]
fn a_lost_read_does_not_stop_an_announcement() {
    announced_despite(Lost::Lookup);
}

#[test]
fn a_lost_lookup_does_not_hide_a_seeder() {
    let dht = LocalDht::start();
    let now = unix(SystemTime::now());

    let found = block(async {
        let directory = directory(&dht).await;
        directory
            .announce(PIN, &seeder(1, now))
            .await
            .expect("announce");
        dht.lose_next(Lost::Lookup, 0..NODES);
        directory.lookup(PIN, now).await.expect("lookup")
    });

    assert_eq!(found, vec![seeder(1, now)]);
}

#[test]
fn an_unreachable_dht_ends_an_announcement_after_one_read() {
    let now = unix(SystemTime::now());

    let error = block(async {
        PinDirectory::with_bootstrap(Some(vec![DEAD_NODE.to_owned()]))
            .await
            .expect("directory")
            .announce(PIN, &seeder(1, now))
            .await
            .expect_err("no node stored the list")
    });

    assert!(
        error.to_string().contains("did not store the seeder list"),
        "{error:#}"
    );
}

#[test]
fn an_announcement_reaches_most_nodes() {
    let dht = LocalDht::start();
    let now = unix(SystemTime::now());

    let found = block(async {
        let directory = directory(&dht).await;
        dht.lose_next(Lost::Store, 0..NODES - 2);
        directory
            .announce(PIN, &seeder(1, now))
            .await
            .expect("announce");
        dht.lose_next(Lost::Lookup, NODES - 2..NODES);
        directory.lookup(PIN, now).await.expect("lookup")
    });

    assert_eq!(found, vec![seeder(1, now)]);
}

#[test]
fn nodes_with_an_older_list_do_not_block_the_only_seeder() {
    let dht = LocalDht::start();
    let now = unix(SystemTime::now());

    let found = block(async {
        let directory = directory(&dht).await;
        let announce = async |announced| {
            directory
                .announce(PIN, &seeder(1, announced))
                .await
                .expect("announce");
        };
        announce(now - 20).await;
        dht.lose_next(Lost::Store, 0..NODES - 2);
        announce(now - 10).await;
        announce(now).await;
        directory.lookup(PIN, now).await.expect("lookup")
    });

    assert_eq!(found, vec![seeder(1, now)]);
}

#[test]
fn a_refresh_replaces_the_entry_of_the_same_seeder() {
    let dht = LocalDht::start();
    let now = unix(SystemTime::now());

    let found = block(async {
        let directory = directory(&dht).await;
        directory
            .announce(PIN, &seeder(1, now - 600))
            .await
            .expect("announce");
        directory
            .announce(PIN, &seeder(1, now))
            .await
            .expect("refresh");
        directory.lookup(PIN, now).await.expect("lookup")
    });

    assert_eq!(found, vec![seeder(1, now)]);
}

#[test]
fn an_announcement_expires_and_a_stopped_seeder_withdraws() {
    let dht = LocalDht::start();
    let now = unix(SystemTime::now());
    let stale = now - ANNOUNCE_TTL.as_secs() - 60;

    block(async {
        let directory = directory(&dht).await;
        directory
            .announce(PIN, &seeder(1, stale))
            .await
            .expect("announce");
        assert!(directory.lookup(PIN, now).await.expect("lookup").is_empty());
        assert_eq!(directory.lookup(PIN, stale).await.expect("lookup").len(), 1);

        directory
            .announce(PIN, &seeder(2, now))
            .await
            .expect("announce");
        directory.withdraw(PIN, &[2; 32]).await.expect("withdraw");
        assert!(directory.lookup(PIN, now).await.expect("lookup").is_empty());
    });
}

#[test]
fn an_announcement_beyond_clock_skew_is_not_live() {
    let now = 1_000_000;

    assert!(seeder(1, now + CLOCK_SKEW_SECONDS).live(now));
    assert!(!seeder(1, now + CLOCK_SKEW_SECONDS + 1).live(now));
    assert!(!seeder(1, now + ANNOUNCE_TTL.as_secs()).live(now));
}

#[test]
fn a_list_round_trips_and_ignores_a_partial_entry() {
    let list = vec![
        seeder(1, 10),
        Seeder {
            addr: None,
            ..seeder(2, 20)
        },
    ];
    let mut bytes = encode(&list);

    assert_eq!(decode(&bytes), list);
    bytes.extend_from_slice(&[9; 10]);
    assert_eq!(decode(&bytes), list);
    assert!(encode(&vec![seeder(3, 30); MAX_ENTRIES]).len() <= 1000);
}
