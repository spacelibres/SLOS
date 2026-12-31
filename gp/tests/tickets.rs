use slos_gp::{Reply, Service};
use slos_ipc::Channel;

fn call(s: &mut Service<'_>, request: &[u8]) -> Reply {
    for b in request {
        assert!(s.dispatch(*b, || 0).is_none());
    }
    s.dispatch(b'\n', || 0).unwrap()
}
#[test]
fn ticket_width_case_and_liveness() {
    let mut ch = Channel::default();
    let (_, rx) = ch.split();
    let mut s = Service::new(rx, 0, 1000, 0, 100);
    for bad in [
        b"TAG".as_slice(),
        b"TAGAAA",
        b"TAGAAAAA",
        b"TAGAAAz",
        b"TAG00AA",
        b"TAGAA\0A",
    ] {
        assert_eq!(call(&mut s, bad), Reply::Denied);
    }
    for (req, n) in [
        (b"TAGAAAA", 0),
        (b"TAGAAAZ", 25),
        (b"TAGAABA", 26),
        (b"TAGZZZZ", 456975),
    ] {
        assert_eq!(call(&mut s, req), Reply::Ticket(n, 0));
    }
    s.supervise(100);
    assert_eq!(call(&mut s, b"TAGAAAA"), Reply::Offline);
}
