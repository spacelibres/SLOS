use slos_rt::dsss::{
    Chip, Error, decode,
    link::{CAPACITY, DataRx, DataTx, lab},
};
use slos_rt::wifi::{self, Station};
const LOCAL: [u8; 6] = [2, 0, 0, 0, 0, 1];
const AP: [u8; 6] = [2, 0, 0, 0, 0, 2];
const OTHER: [u8; 6] = [2, 0, 0, 0, 0, 3];

// Separate MSB-first FCS and header CRC, explicit delay cells and a
// time-ordered sign mask. No production encoder or decoder helpers.
fn down(flags: u8, n: usize) -> Vec<u8> {
    let mut f = vec![8, flags, 0, 0];
    for a in [LOCAL, AP, OTHER] {
        f.extend(a);
    }
    f.extend([0x90, 0x34]);
    f.extend((24..n).map(|i| (i * 133 + 45) as u8));
    let mut reg = !0u32;
    for byte in &f {
        for i in 0..8 {
            let bit = (reg >> 31) ^ u32::from((byte >> i) & 1);
            reg = (reg << 1) ^ (bit * 0x04c11db7);
        }
    }
    f.extend((!reg).reverse_bits().to_le_bytes());
    f
}

fn reference(f: &[u8]) -> Vec<Chip> {
    let mut bytes = vec![255; 16];
    bytes.extend([160, 243, 10, 0]);
    bytes.extend(((f.len() * 8) as u16).to_le_bytes());
    let mut reg = !0u16;
    for b in &bytes[18..] {
        for i in 0..8 {
            let feedback = (reg >> 15) ^ u16::from((b >> i) & 1);
            reg = (reg << 1) ^ (feedback * 0x1021);
        }
    }
    bytes.extend((!reg).reverse_bits().to_le_bytes());
    bytes.extend_from_slice(f);
    let mut delays = [1u8, 1, 0, 1, 1, 0, 0];
    let mut phase = 0;
    let mut out = Vec::new();
    for b in bytes {
        for k in 0..8 {
            let bit = ((b >> k) & 1) ^ delays[3] ^ delays[6];
            delays.rotate_right(1);
            delays[0] = bit;
            phase ^= bit;
            for pos in (0..11).rev() {
                let positive = (0b10110111000u16 >> pos) & 1 != u16::from(phase);
                out.push([if positive { 1 } else { -1 }, 0]);
            }
        }
    }
    out
}

#[test]
fn all_chips() {
    let mut rx = DataRx::new();
    let mut sta = Station::new(LOCAL, AP, 0).unwrap();
    for len in [24, 25, 27, 28, 31, 32, 60, 255, 256, 511, 1024, 1499, 1500] {
        let f = down(2, len);
        let chips = reference(&f);
        let mut tx = DataTx::new(&f).unwrap();
        assert_eq!(tx.len(), chips.len());
        assert_eq!(tx.fill(&mut []), 0);
        let mut index = 0;
        for chunk in [1, 10, 11, 12, 19, 87, 88, 89, 211, 509]
            .into_iter()
            .cycle()
        {
            let mut dst = vec![[91, 90]; chunk];
            let n = tx.fill(&mut dst);
            assert_eq!(&dst[..n], &chips[index..index + n]);
            assert!(dst[n..].iter().all(|v| *v == [91, 90]));
            index += n;
            assert_eq!(tx.len(), chips.len() - index);
            if n < chunk {
                break;
            }
        }
        assert_eq!(index, chips.len());
        assert!(tx.next().is_none() && tx.next().is_none());
        assert_eq!(decode(&chips).unwrap().octets, f.len());
        let mut stream = chips.iter().map(|[x, _]| [-65 * x, 31 * x]);
        let mpdu = rx.aligned(&mut stream).unwrap();
        assert_eq!(mpdu, f);
        let data = sta.receive(mpdu).unwrap();
        assert_eq!(
            (data.source, data.destination, data.sequence),
            (OTHER, LOCAL, 0x349)
        );
        assert_eq!(data.body, &f[24..len]);
    }
}

#[test]
fn boundaries() {
    let mut rx = DataRx::new();
    let a = down(2, 32);
    let b = down(10, 1500);
    let mut two = DataTx::new(&a).unwrap().chain(DataTx::new(&b).unwrap());
    let mut sta = Station::new(LOCAL, AP, 0).unwrap();
    let first = rx.aligned(&mut two).unwrap();
    assert_eq!(first, a);
    sta.receive(first).unwrap();
    let retry = rx.aligned(&mut two).unwrap();
    assert_eq!(retry, b);
    assert_eq!(sta.receive(retry), Err(wifi::Error::Duplicate));
    assert_eq!(two.next(), None);
    let mut chips = reference(&a);
    for cut in [0, 1, 10, 11, 12, 2111, 2112, chips.len() - 1] {
        assert_eq!(
            rx.aligned(&mut chips[..cut].iter().copied()),
            Err(Error::Truncated)
        );
    }
    for p in &mut chips[2112..2123] {
        p[0] = -p[0];
    }
    assert_eq!(rx.aligned(&mut chips.into_iter()), Err(Error::Fcs));
    assert_eq!(rx.aligned(&mut DataTx::new(&a).unwrap()).unwrap(), a);
}

#[test]
fn rejected() {
    for flags in [0, 3, 6, 66, 130] {
        let frame = down(flags, 30);
        assert!(matches!(DataTx::new(&frame), Err(Error::Frame)));
        assert_eq!(
            DataRx::new().aligned(&mut reference(&frame).into_iter()),
            Err(Error::Frame)
        );
    }
    for n in [0, 27, 1505] {
        assert!(matches!(DataTx::new(&vec![0; n]), Err(Error::Length)));
    }
    let mut bad = down(2, 100);
    bad[24] ^= 1;
    assert!(matches!(DataTx::new(&bad), Err(Error::Fcs)));
    let mut sta = Station::new(LOCAL, AP, 4095).unwrap();
    let mut scratch = [0xa5; CAPACITY];
    assert!(matches!(
        DataTx::uplink(&mut sta, OTHER, &[0; 1477], &mut scratch),
        Err(wifi::Error::Length)
    ));
    assert!(matches!(
        DataTx::uplink(&mut sta, [0; 6], &[], &mut scratch),
        Err(wifi::Error::Address)
    ));
    assert!(scratch.iter().all(|x| *x == 0xa5));
    for seq in [4095u16, 0] {
        let tx = DataTx::uplink(&mut sta, OTHER, &[99; 1476], &mut scratch).unwrap();
        let chips = tx.collect::<Vec<_>>();
        assert_eq!(chips, reference(&scratch));
        assert_eq!(scratch[22..24], (seq << 4).to_le_bytes());
    }
}

#[test]
fn trial() {
    let mut bench = lab::Trial::begin();
    assert_eq!(bench.totals(), (0, 0));
    for _ in 0..8 {
        bench.step().unwrap();
    }
    assert!(bench.step().is_none());
    assert_eq!(bench.totals(), (8, 456896));
    assert_eq!(lab::verify("LINK synthetic 8 456896 103"), Some(103));
    for bad in [
        "LINK synthetic 8 456896 0",
        "LINK synthetic 8 456895 1",
        "LINK synthetic 7 456896 1",
        "LINK live 8 456896 1",
        "LINK synthetic 8 456896 1 0",
    ] {
        assert_eq!(lab::verify(bad), None);
    }
}
