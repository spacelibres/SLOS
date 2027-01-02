//! smoltcp on the same GP Ethernet port used by the block echo example.
use alloc::{boxed::Box, vec};
use esp_hal::time::Instant;
use slos_esp_wifi::{Error, Ethernet, Port};
use slos_gp::station::DATA;
#[cfg(not(feature = "direct"))]
use smoltcp::socket::tcp;
use smoltcp::{
    iface::{Config, Interface, SocketHandle, SocketSet},
    phy::{self, Device},
    socket::udp,
    time::Instant as Tick,
    wire::{EthernetAddress, IpCidr, Ipv4Address},
};

struct Adapter<'a, 'd> {
    port: Port<'a, 'd>,
    frame: Box<[u8; 1514]>,
    lost: bool,
    #[cfg(feature = "ap")]
    lease: slos_pair_reference::Server,
}
struct Rx<'a>(&'a [u8]);
struct Tx<'a, 'b, 'd>(&'a mut Port<'b, 'd>, &'a mut bool);
impl phy::RxToken for Rx<'_> {
    fn consume<R, F: FnOnce(&[u8]) -> R>(self, f: F) -> R {
        f(self.0)
    }
}
impl phy::TxToken for Tx<'_, '_, '_> {
    fn consume<R, F: FnOnce(&mut [u8]) -> R>(self, len: usize, f: F) -> R {
        let mut buf = [0; 1514];
        let result = f(&mut buf[..len]);
        // Busy is a dropped datagram at this boundary. Both protocols retry.
        if !matches!(self.0.send(&buf[..len]), Ok(()) | Err(Error::Busy)) {
            *self.1 = true
        }
        result
    }
}
impl<'b, 'd> Device for Adapter<'b, 'd> {
    type RxToken<'a>
        = Rx<'a>
    where
        Self: 'a;
    type TxToken<'a>
        = Tx<'a, 'b, 'd>
    where
        Self: 'a;
    fn receive(&mut self, _: Tick) -> Option<(Rx<'_>, Tx<'_, 'b, 'd>)> {
        let n = match self.port.receive(self.frame.as_mut()) {
            Ok(Some(n)) => n,
            Err(Error::Down) => {
                self.lost = true;
                return None;
            }
            _ => return None,
        };
        let data = &self.frame[..n];
        #[cfg(feature = "ap")]
        {
            let mut out = [0; slos_pair_reference::SIZE];
            if let Some(size) = self.lease.respond(self.port.address(), data, &mut out) {
                let _ = self.port.send(&out[..size]);
                return None;
            }
            if !self.lease.peer().is_some_and(|addr| data[6..12] == addr) {
                return None;
            }
        }
        Some((Rx(data), Tx(&mut self.port, &mut self.lost)))
    }
    fn transmit(&mut self, _: Tick) -> Option<Tx<'_, 'b, 'd>> {
        (!self.lost).then_some(Tx(&mut self.port, &mut self.lost))
    }
    fn capabilities(&self) -> phy::DeviceCapabilities {
        let mut caps = phy::DeviceCapabilities::default();
        caps.max_transmission_unit = self.port.mtu();
        caps
    }
}
pub struct Network<'a, 'd> {
    dev: Adapter<'a, 'd>,
    iface: Interface,
    sockets: SocketSet<'static>,
    #[cfg(not(feature = "direct"))]
    control: SocketHandle,
    data: SocketHandle,
}
fn clock() -> Tick {
    Tick::from_micros(Instant::now().duration_since_epoch().as_micros() as i64)
}
impl<'a, 'd> Network<'a, 'd> {
    #[cfg(not(feature = "direct"))]
    pub fn new(port: Port<'a, 'd>, addr: Ipv4Address) -> Self {
        Self::with_prefix(port, addr, 24)
    }
    pub fn with_prefix(port: Port<'a, 'd>, addr: Ipv4Address, prefix: u8) -> Self {
        let mut cfg = Config::new(EthernetAddress(port.address()).into());
        cfg.random_seed = esp_hal::rng::Rng::new().random() as u64;
        let mut dev = Adapter {
            port,
            frame: Box::new([0; 1514]),
            lost: false,
            #[cfg(feature = "ap")]
            lease: Default::default(),
        };
        let mut iface = Interface::new(cfg, &mut dev, clock());
        iface.update_ip_addrs(|ips| ips.push(IpCidr::new(addr.into(), prefix)).unwrap());
        let mut sockets = SocketSet::new(vec![]);
        #[cfg(not(feature = "direct"))]
        let control = {
            let stream = || tcp::SocketBuffer::new(vec![0; 512]);
            let mut tcp = tcp::Socket::new(stream(), stream());
            tcp.set_timeout(Some(smoltcp::time::Duration::from_secs(6)));
            sockets.add(tcp)
        };
        let datagrams =
            || udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 4], vec![0; 1024]);
        let mut udp = udp::Socket::new(datagrams(), datagrams());
        udp.bind(DATA).unwrap();
        let data = sockets.add(udp);
        Self {
            dev,
            iface,
            sockets,
            #[cfg(not(feature = "direct"))]
            control,
            data,
        }
    }
    #[cfg(not(feature = "direct"))]
    pub fn tcp(&mut self) -> &mut tcp::Socket<'static> {
        self.sockets.get_mut(self.control)
    }
    pub fn udp(&mut self) -> &mut udp::Socket<'static> {
        self.sockets.get_mut(self.data)
    }
    #[cfg(all(feature = "sta", not(feature = "direct")))]
    pub fn connect(&mut self, local: u16) -> Result<(), u8> {
        self.sockets
            .get_mut::<tcp::Socket>(self.control)
            .connect(
                self.iface.context(),
                (slos_pair_reference::SERVER, slos_gp::station::CONTROL),
                local,
            )
            .map_err(|_| 41)
    }
    pub fn poll(&mut self) -> Result<(), u8> {
        self.iface.poll(clock(), &mut self.dev, &mut self.sockets);
        if self.dev.lost { Err(42) } else { Ok(()) }
    }
}
