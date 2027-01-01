use super::{Error, Ethernet};
use core::task::{Context, Waker};
use embassy_net_driver::{Driver, RxToken, TxToken};
use esp_radio::wifi::{Interface, WifiController};
use slos_gp::radio::{MAX_FRAME, copy_rx, validate_tx};

#[derive(Debug, Default, Clone, Copy)]
pub struct Stats {
    pub received: u32,
    pub submitted: u32,
    pub busy: u32,
    pub rejected: u32,
}
pub struct Port<'a, 'd> {
    iface: Interface,
    controller: &'a WifiController<'d>,
    station: bool,
    stats: Stats,
}
impl<'a, 'd> Port<'a, 'd> {
    /// Take the station interface back from the IP stack after configuration.
    pub fn station(controller: &'a WifiController<'d>, interface: Interface) -> Self {
        Self {
            iface: interface,
            controller,
            station: true,
            stats: Stats::default(),
        }
    }
    pub fn access_point(controller: &'a WifiController<'d>) -> Self {
        Self {
            iface: Interface::access_point(),
            controller,
            station: false,
            stats: Stats::default(),
        }
    }
    pub fn stats(&self) -> Stats {
        self.stats
    }
    pub fn into_interface(self) -> Interface {
        self.iface
    }
    fn ready(&self) -> Result<(), Error> {
        if self.station && !self.controller.is_connected() {
            return Err(Error::Down);
        }
        Ok(())
    }
}
impl Ethernet for Port<'_, '_> {
    fn address(&self) -> [u8; 6] {
        self.iface.mac_address()
    }
    fn mtu(&self) -> usize {
        self.iface
            .capabilities()
            .max_transmission_unit
            .min(MAX_FRAME)
    }
    fn send(&mut self, frame: &[u8]) -> Result<(), Error> {
        self.ready()?;
        if let Err(e) = validate_tx(frame, self.address(), self.mtu()) {
            self.stats.rejected = self.stats.rejected.saturating_add(1);
            return Err(e);
        }
        let Some(t) = Driver::transmit(&mut self.iface, &mut Context::from_waker(Waker::noop()))
        else {
            self.stats.busy = self.stats.busy.saturating_add(1);
            return Err(Error::Busy);
        };
        t.consume(frame.len(), |b| b.copy_from_slice(frame));
        self.stats.submitted = self.stats.submitted.saturating_add(1);
        Ok(())
    }
    fn receive(&mut self, out: &mut [u8]) -> Result<Option<usize>, Error> {
        self.ready()?;
        let mtu = self.mtu();
        let Some((rx, _)) =
            Driver::receive(&mut self.iface, &mut Context::from_waker(Waker::noop()))
        else {
            return Ok(None);
        };
        match rx.consume(|frame| copy_rx(frame, out, mtu)) {
            Ok(n) => {
                self.stats.received = self.stats.received.saturating_add(1);
                Ok(Some(n))
            }
            Err(e) => {
                self.stats.rejected = self.stats.rejected.saturating_add(1);
                Err(e)
            }
        }
    }
}
