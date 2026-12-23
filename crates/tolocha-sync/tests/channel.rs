//! Specification 005, contracts/sync-protocol.md "Sesión": the encrypted connection.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::net::{TcpListener, TcpStream};
use std::thread;

use tolocha_sync::channel::{Frame, Keys, PIECE, Receiver, Sender, open};
use tolocha_sync::wire::{MAX_MESSAGE, Message};

type End = tolocha_sync::Result<(Sender, Receiver, [u8; 32])>;

fn pair(a: Option<[u8; 32]>, b: Option<[u8; 32]>) -> (End, End, Keys, Keys) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (left, right) = (Keys::generate().unwrap(), Keys::generate().unwrap());
    let responder = right.clone();
    let thread = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        open(stream, false, &responder, b.as_ref())
    });
    let first = open(
        TcpStream::connect(address).unwrap(),
        true,
        &left,
        a.as_ref(),
    );
    (first, thread.join().unwrap(), left, right)
}

#[test]
fn each_side_learns_the_key_of_the_other() {
    let (a, b, left, right) = pair(None, None);
    assert_eq!(a.unwrap().2, right.public);
    assert_eq!(b.unwrap().2, left.public);
}

#[test]
fn another_preshared_key_is_refused() {
    let (a, b, ..) = pair(Some([1; 32]), Some([2; 32]));
    // The initiator only learns of it when nothing more comes.
    assert!(b.is_err());
    assert!(
        a.map(|(_, mut rx, _)| rx.receive())
            .map_or(true, |r| r.is_err())
    );
}

#[test]
fn long_messages_travel_in_pieces_up_to_a_limit() {
    let (a, b, ..) = pair(None, None);
    let (mut tx, ..) = a.unwrap();
    let (_, mut rx, _) = b.unwrap();
    let long = Message::GetFile {
        hash: "x".repeat(3 * PIECE),
    };
    let sent = thread::spawn(move || {
        tx.send(&long).unwrap();
        tx.send_piece(&vec![7; PIECE]).unwrap();
        assert!(tx.send_piece(&vec![7; PIECE + 1]).is_err());
        let huge = Message::GetFile {
            hash: "x".repeat(MAX_MESSAGE),
        };
        assert!(tx.send(&huge).is_err());
    });
    assert!(matches!(rx.message().unwrap(), Message::GetFile { hash } if hash.len() == 3 * PIECE));
    assert!(matches!(rx.receive().unwrap(), Frame::Piece(p) if p.len() == PIECE));
    sent.join().unwrap();
}

#[test]
fn a_message_of_a_later_version_is_ignored() {
    let text = r#"{"type":"something_new","field":1}"#;
    assert!(matches!(
        serde_json::from_str::<Message>(text).unwrap(),
        Message::Unknown
    ));
    let extra = r#"{"type":"ack","seq":3,"later":true}"#;
    assert!(matches!(
        serde_json::from_str::<Message>(extra).unwrap(),
        Message::Ack { seq: 3 }
    ));
}
