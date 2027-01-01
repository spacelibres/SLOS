use slos_rt::dsss::{Error, decode, fixture::*, header_crc};

#[test]
fn reference() {
    assert_eq!(header_crc([10, 0, 192, 0]), 0xeada);
    let mut buf = [[0; 2]; SIZE];
    for i in 0..CASE_COUNT {
        assert!(check(&mut buf, i), "case {i}");
    }
}
#[test]
fn extremes() {
    let mut buf = [[0; 2]; SIZE];
    for a in [i8::MIN, i8::MAX, 0] {
        buf.fill([a, a]);
        assert_eq!(decode(&buf), Err(Error::Sync));
    }
    for len in [0, 11, 2111, 2112, 3000, 6335] {
        let x = sample(&mut buf, 0, 0).unwrap();
        assert_eq!(decode(&x[..len]), Err(Error::Truncated));
    }
}
#[test]
fn identity() {
    let mut buf = [[0; 2]; SIZE];
    let n = sample(&mut buf, 0, 10).unwrap().len();
    for [i, q] in &mut buf[..n] {
        *i = -*i;
        *q = -*q;
    }
    assert_eq!(decode(&buf[..n]).unwrap().channel, Some(6));
    assert_eq!(
        decode(sample(&mut buf, 7, 0).unwrap()).unwrap().channel,
        Some(11)
    );
}
#[test]
fn evidence() {
    assert_eq!(verify("DSSS synthetic 4194303 1"), Some(1));
    for bad in [
        "DSSS live 4194303 1",
        "DSSS synthetic 4194303 0",
        "DSSS synthetic 4194302 1",
        "DSSS synthetic 4194303 2 1",
    ] {
        assert_eq!(verify(bad), None);
    }
}
