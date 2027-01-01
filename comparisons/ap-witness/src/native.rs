use super::fresh;
use std::{
    mem::{offset_of, size_of},
    ptr::{addr_of, null, null_mut},
    thread::sleep,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::{Foundation::HANDLE, NetworkManagement::WiFi::*};

struct Client(HANDLE);
impl Drop for Client {
    fn drop(&mut self) {
        // SAFETY: one owned WLAN client handle.
        unsafe {
            WlanCloseHandle(self.0, null());
        }
    }
}
struct List<T>(*mut T);
impl<T> Drop for List<T> {
    fn drop(&mut self) {
        // SAFETY: successful WLAN API outputs, freed exactly once.
        unsafe {
            WlanFreeMemory(self.0.cast());
        }
    }
}
fn check(v: u32) -> Result<(), u32> {
    if v == 0 { Ok(()) } else { Err(v) }
}
fn time() -> u64 {
    116444736000000000
        + (SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
            / 100) as u64
}
pub(super) fn observe(name: &[u8], local: bool) -> Result<Option<(i32, u64)>, u32> {
    let mut level = 0;
    let mut handle = null_mut();
    // SAFETY: out parameters valid, reserved inputs zero. Handle owned until drop.
    unsafe { check(WlanOpenHandle(2, null(), &mut level, &mut handle))? }
    let client = Client(handle);
    let mut list = null_mut();
    // SAFETY: API creates a contiguous list; only the currently connected
    // interface is used. No association, profile or address is requested.
    let interface = unsafe {
        check(WlanEnumInterfaces(client.0, null(), &mut list))?;
        if list.is_null() {
            return Err(13);
        }
        let list = List(list);
        let n = (*list.0).dwNumberOfItems as usize;
        if n > 256 {
            return Err(13);
        }
        let ptr = addr_of!((*list.0).InterfaceInfo).cast::<WLAN_INTERFACE_INFO>();
        (0..n)
            .find_map(|i| {
                let v = &*ptr.add(i);
                (v.isState == wlan_interface_state_connected).then_some(v.InterfaceGuid)
            })
            .ok_or(1168u32)?
    };
    let mut target = DOT11_SSID {
        uSSIDLength: name.len() as u32,
        ..Default::default()
    };
    target.ucSSID[..name.len()].copy_from_slice(name);
    let mut start = 0;
    let deadline = Instant::now();
    super::request_scan(
        || {
            start = time();
            // SAFETY: GUID and exact target remain live. No custom information elements.
            unsafe {
                check(WlanScan(
                    client.0,
                    &interface,
                    if local { null() } else { &target },
                    null(),
                    null(),
                ))
            }
        },
        |ms| sleep(Duration::from_millis(ms)),
    )?;
    let mut busy = false;
    while deadline.elapsed() < Duration::from_secs(5) {
        sleep(Duration::from_millis(200));
        let mut p = null_mut();
        // SAFETY: use only the requested secured infrastructure BSS, check
        // bounds before accessing fixed-size entries. Never follow IE offsets.
        unsafe {
            let rc = WlanGetNetworkBssList(
                client.0,
                &interface,
                &target,
                dot11_BSS_type_infrastructure,
                1,
                null(),
                &mut p,
            );
            busy = rc == 170;
            if busy || rc == 1168 {
                continue;
            }
            check(rc)?;
            if p.is_null() {
                return Err(13);
            }
            let list = List(p);
            let n = (*list.0).dwNumberOfItems as usize;
            let total = (*list.0).dwTotalSize as usize;
            let max = total.saturating_sub(offset_of!(WLAN_BSS_LIST, wlanBssEntries))
                / size_of::<WLAN_BSS_ENTRY>();
            if total > isize::MAX as usize || n > max {
                return Err(13);
            }
            let entries = addr_of!((*list.0).wlanBssEntries).cast::<WLAN_BSS_ENTRY>();
            for i in 0..n {
                let b = &*entries.add(i);
                if b.dot11Ssid.uSSIDLength == target.uSSIDLength
                    && &b.dot11Ssid.ucSSID[..name.len()] == name
                    && b.ulChCenterFrequency == 2_437_000
                    && (-127..0).contains(&b.lRssi)
                    && let Some(age) = fresh(start, b.ullHostTimestamp, time())
                {
                    return Ok(Some((b.lRssi, age)));
                }
            }
        }
    }
    if busy { Err(170) } else { Ok(None) }
}
