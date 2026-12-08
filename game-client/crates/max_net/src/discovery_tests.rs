//! Unit tests of the packet-28 discovery beacon (`max_net::discovery`).

use std::net::Ipv4Addr;
use std::time::Duration;

use super::*;

fn status() -> DiscoveryStatus {
    DiscoveryStatus {
        host_node: 10,
        host_name: "Commander".to_string(),
        game_version: DEFAULT_GAME_VERSION,
        port: 31_554,
        players: 2,
        min_players: 2,
        locked: false,
        world_index: 4,
        rng_seed: 0x0102_0304,
    }
}

#[test]
fn the_query_is_a_packet_28_frame() {
    let query = encode_query();

    assert_eq!(query, vec![0x6C, 0x00, 0x00]);
    assert!(is_query(&query));
    assert!(!is_query(&encode_reply(&status())));
    assert!(!is_query(b""));
}

#[test]
fn the_reply_carries_the_standard_packet_44_body_and_the_extension() {
    let reply = encode_reply(&status());
    let host = decode_reply(&reply, Ipv4Addr::LOCALHOST).expect("decoded reply");

    // Packet 44 is the standard lobby announce frame (`0x50 + 0x2C`).
    assert_eq!(reply[0], 0x7C);
    assert_eq!(host.host_node, 10);
    assert_eq!(host.host_name, "Commander");
    assert_eq!(host.game_version, DEFAULT_GAME_VERSION);
    assert_eq!(host.port, 31_554);
    assert_eq!(host.players, 2);
    assert_eq!(host.min_players, 2);
    assert!(!host.locked);
    assert_eq!(host.world_index, 4);
    assert_eq!(host.rng_seed, 0x0102_0304);
}

#[test]
fn a_plain_packet_44_answer_is_accepted_with_defaults() {
    let mut reply = encode_reply(&status());

    // Cut the BRH extension: the oracle-compatible prefix stays.
    reply.truncate(11 + "Commander".len());
    let host = decode_reply(&reply, Ipv4Addr::LOCALHOST).expect("plain 44");

    assert_eq!(host.host_name, "Commander");
    assert_eq!(host.port, crate::DEFAULT_HOST_PORT);
    assert_eq!(host.players, 1);
    assert_eq!(host.min_players, 2);
    assert_eq!(host.world_index, -1);
}

#[test]
fn a_wrong_game_version_or_a_broken_frame_is_not_listed() {
    let mut reply = encode_reply(&status());

    // Byte 3 is the first byte of `game_version` (node u16 at 1..3).
    reply[3] ^= 0xFF;
    assert!(decode_reply(&reply, Ipv4Addr::LOCALHOST).is_none());

    assert!(decode_reply(b"", Ipv4Addr::LOCALHOST).is_none());
    assert!(decode_reply(b"not a packet", Ipv4Addr::LOCALHOST).is_none());
}

#[test]
fn the_server_answers_a_query_on_the_loopback() {
    let mut server = DiscoveryServer::bind(Ipv4Addr::LOCALHOST, 0).expect("bind the beacon");
    let port = server.local_port().expect("bound port");
    server.set_status(&status());

    assert_eq!(server.poll(), 0, "no query yet");

    // A client probe; the server is polled from this thread after the send.
    let query = encode_query();
    let client = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).expect("client socket");
    client
        .send_to(&query, (Ipv4Addr::LOCALHOST, port))
        .expect("send the query");

    // The datagram is queued; give the kernel a moment and poll.
    let mut answered = 0;
    for _ in 0..50 {
        answered += server.poll();
        if answered > 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(answered, 1);

    client
        .set_read_timeout(Some(Duration::from_secs(1)))
        .expect("read timeout");
    let mut buffer = [0u8; MAX_DISCOVERY_DATAGRAM];
    let (length, _) = client.recv_from(&mut buffer).expect("answer");
    let host = decode_reply(&buffer[..length], Ipv4Addr::LOCALHOST).expect("host");

    assert_eq!(host.host_name, "Commander");
    assert_eq!(host.port, 31_554);
}
