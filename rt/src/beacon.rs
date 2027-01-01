//! Shared parser for an infrastructure beacon with the FCS already removed.
//! Never concludes that an actual FCS was present or valid.
pub fn valid(data: &[u8]) -> bool {
    structure(data).is_some()
}
fn structure(data: &[u8]) -> Option<()> {
    // Infrastructure beacon subset. Validate tagged lengths without retaining identifiers.
    if data.len() < 36
        || data[0] != 0x80
        || data[1] & 0x47 != 0
        || data[4..10] != [255; 6]
        || data[10] & 1 != 0
        || data[10..16] == [0; 6]
        || data[10..16] != data[16..22]
        || data[22] & 15 != 0
        || data[32..34] == [0, 0]
        || data[34] & 3 != 1
    {
        return None;
    }
    let mut tags = &data[36..];
    let mut ssid = false;
    let mut rates = false;
    while !tags.is_empty() {
        let n = *tags.get(1)? as usize;
        match tags[0] {
            0 if !ssid && n <= 32 => ssid = true,
            1 if !rates && (1..=8).contains(&n) => rates = true,
            0 | 1 => return None,
            _ => {}
        }
        tags = tags.get(2 + n..)?;
    }
    (ssid && rates).then_some(())
}
pub fn channel(data: &[u8]) -> Option<u8> {
    if !valid(data) {
        return None;
    }
    let mut tags = data.get(36..)?;
    let mut ds = None;
    let mut ht = None;
    while !tags.is_empty() {
        let n = *tags.get(1)? as usize;
        let value = tags.get(2..2 + n)?;
        match tags[0] {
            3 if n == 1 && ds.is_none() => ds = Some(value[0]),
            61 if n == 22 && ht.is_none() => ht = Some(value[0]),
            3 | 61 => return None,
            _ => {}
        }
        tags = &tags[2 + n..];
    }
    let channel = ds.or(ht)?;
    ((1..=14).contains(&channel) && ht.is_none_or(|h| h == channel)).then_some(channel)
}

/// The first information element must contain the requested, non-hidden SSID.
/// Match the exact octets, including any non-UTF8 bytes, with no prefix match.
pub fn matches(data: &[u8], name: &[u8]) -> bool {
    (1..=32).contains(&name.len())
        && name.iter().any(|b| *b != 0)
        && channel(data) == Some(6)
        && data.get(36..38) == Some(&[0, name.len() as u8][..])
        && data.get(38..38 + name.len()) == Some(name)
}
