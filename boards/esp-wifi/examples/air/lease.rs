//! Use the actual station Ethernet interface, with a single DHCPv4 socket.
use core::task::{Context, Waker};
use embassy_net_driver::{Driver, RxToken, TxToken};
use esp_radio::wifi::{Interface, WifiController, WifiRxToken, WifiTxToken};
use smoltcp::{
    iface::{Config, Interface as Net, SocketSet, SocketStorage},
    phy,
    socket::dhcpv4,
    time::Instant,
    wire::EthernetAddress,
};

struct Device(Interface);
struct Rx(WifiRxToken);
struct Tx(WifiTxToken);
impl phy::RxToken for Rx {
    fn consume<R, F: FnOnce(&[u8]) -> R>(self, f: F) -> R {
        self.0.consume(|frame| f(frame))
    }
}
impl phy::TxToken for Tx {
    fn consume<R, F: FnOnce(&mut [u8]) -> R>(self, len: usize, f: F) -> R {
        self.0.consume(len, f)
    }
}
impl phy::Device for Device {
    type RxToken<'a> = Rx;
    type TxToken<'a> = Tx;
    fn receive(&mut self, _: Instant) -> Option<(Rx, Tx)> {
        Driver::receive(&mut self.0, &mut Context::from_waker(Waker::noop()))
            .map(|(r, t)| (Rx(r), Tx(t)))
    }
    fn transmit(&mut self, _: Instant) -> Option<Tx> {
        Driver::transmit(&mut self.0, &mut Context::from_waker(Waker::noop())).map(Tx)
    }
    fn capabilities(&self) -> phy::DeviceCapabilities {
        let mut c = phy::DeviceCapabilities::default();
        c.max_transmission_unit = self.0.capabilities().max_transmission_unit;
        c
    }
}

pub fn acquire(wifi: &WifiController<'_>) -> Option<(smoltcp::wire::Ipv4Cidr, Interface)> {
    let mut dev = Device(Interface::station());
    let mut cfg = Config::new(EthernetAddress(dev.0.mac_address()).into());
    let boot = esp_hal::time::Instant::now();
    cfg.random_seed = esp_hal::rng::Rng::new().random() as u64;
    let mut iface = Net::new(cfg, &mut dev, Instant::ZERO);
    let mut storage = [SocketStorage::EMPTY];
    let mut sockets = SocketSet::new(&mut storage[..]);
    let h = sockets.add(dhcpv4::Socket::new());
    while wifi.is_connected() && boot.elapsed().as_secs() < 20 {
        let now = Instant::from_micros(boot.elapsed().as_micros() as i64);
        iface.poll(now, &mut dev, &mut sockets);
        if let Some(dhcpv4::Event::Configured(c)) = sockets.get_mut::<dhcpv4::Socket>(h).poll() {
            let ip = c.address.address();
            let local = ip.is_private() && (8..=30).contains(&c.address.prefix_len());
            if (if cfg!(feature = "direct") {
                local
            } else {
                ip == slos_pair_reference::CLIENT
                    && c.router == Some(slos_pair_reference::SERVER)
                    && c.address.prefix_len() == 24
            }) && c
                .router
                .is_some_and(|gw| gw != ip && c.address.contains_addr(&gw))
            {
                iface.update_ip_addrs(|addrs| addrs.push(c.address.into()).unwrap());
                return Some((c.address, dev.0));
            }
        }
        esp_hal::delay::Delay::new().delay_millis(1);
    }
    None
}
