use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use if_addrs::{IfAddr, Ifv4Addr};
use mdns_sd::{IfKind, Receiver, ServiceDaemon, ServiceEvent, ServiceInfo};
use std::{collections::HashMap, net::SocketAddrV4};

const SERVICE: &str = "_quickdrop._tcp.local.";
const MDNS: &str =
    "Cannot start Bonjour discovery. Allow QuickDrop on your local network and try again.";
const LAN: &str = "Connect both laptops to the same private Wi-Fi or Ethernet network.";

#[cfg(feature = "smoke")]
fn interface() -> Result<Ifv4Addr> {
    // The desktop smoke suite must never advertise on a physical interface.
    if_addrs::get_if_addrs()
        .map_err(|_| LAN)?
        .into_iter()
        .find_map(|i| match i.addr {
            IfAddr::V4(a) if a.ip == Ipv4Addr::LOCALHOST => Some(a),
            _ => None,
        })
        .ok_or(LAN)
}

#[cfg(not(feature = "smoke"))]
fn interface() -> Result<Ifv4Addr> {
    let preferred = crate::address();
    if_addrs::get_if_addrs()
        .map_err(|_| LAN)?
        .into_iter()
        .filter(|i| i.is_oper_up() && !i.is_p2p())
        .filter_map(|i| match i.addr {
            IfAddr::V4(a) if a.ip.is_private() || a.ip.is_link_local() => Some(a),
            _ => None,
        })
        .max_by_key(|a| (preferred == Some(a.ip), a.ip.is_private()))
        .ok_or(LAN)
}

pub(super) fn allowed(net: &Ifv4Addr, ip: Ipv4Addr) -> bool {
    let mask = u32::from(net.netmask);
    let addr = u32::from(ip);
    ip != net.ip
        && (ip.is_private() || ip.is_link_local())
        && mask != 0
        && (addr & mask) == (u32::from(net.ip) & mask)
        && Some(ip) != net.broadcast
        && (addr & !mask) != 0
}

#[derive(Clone, Serialize)]
pub(super) struct Peer {
    pub id: String,
    pub name: String,
    #[serde(skip)]
    pub addr: SocketAddrV4,
    #[serde(skip)]
    pub cert: Vec<u8>,
}

pub(super) struct Discovery {
    daemon: ServiceDaemon,
    events: Receiver<ServiceEvent>,
    pub net: Ifv4Addr,
    pub name: String,
    registration: Option<String>,
    peers: HashMap<String, Peer>,
}

impl Discovery {
    pub fn open() -> Result<Self> {
        Self::on(interface()?)
    }
    fn on(net: Ifv4Addr) -> Result<Self> {
        let daemon = ServiceDaemon::new().map_err(|_| MDNS)?;
        let Ok(events) = daemon
            .disable_interface(IfKind::All)
            .and_then(|_| daemon.enable_interface(IfKind::Addr(net.ip.into())))
            .and_then(|_| daemon.browse(SERVICE))
        else {
            let _ = daemon.shutdown();
            return Err(MDNS);
        };
        let platform = if cfg!(target_os = "macos") {
            "Mac"
        } else if cfg!(target_os = "linux") {
            "Linux"
        } else {
            "Windows"
        };
        let name = format!("{platform} {:04X}", rand::random::<u16>());
        Ok(Self {
            daemon,
            events,
            net,
            name,
            registration: None,
            peers: HashMap::new(),
        })
    }
    pub fn advertise(&mut self, port: u16, cert: &[u8]) -> Result<()> {
        let id = format!("qd-{:016x}", rand::random::<u64>());
        let mut props = HashMap::from([
            ("v".to_string(), "1".to_string()),
            ("name".into(), self.name.clone()),
        ]);
        // TXT attributes are limited to 255 bytes. Only the ephemeral public
        // certificate is advertised, never a private key or a filename.
        for (i, part) in STANDARD.encode(cert).as_bytes().chunks(220).enumerate() {
            props.insert(format!("c{i}"), String::from_utf8(part.to_vec()).unwrap());
        }
        let mut service = ServiceInfo::new(
            SERVICE,
            &id,
            &format!("{id}.local."),
            std::net::IpAddr::V4(self.net.ip),
            port,
            props,
        )
        .map_err(|_| MDNS)?;
        service.set_interfaces(vec![IfKind::Addr(self.net.ip.into())]);
        let fullname = service.get_fullname().to_owned();
        self.daemon.register(service).map_err(|_| MDNS)?;
        self.registration = Some(fullname);
        Ok(())
    }
    pub fn hide(&mut self) {
        if let Some(id) = self.registration.take() {
            let _ = self.daemon.unregister(&id);
        }
    }
    pub fn refresh(&mut self) {
        for event in self.events.try_iter().take(128) {
            match event {
                ServiceEvent::ServiceResolved(s) => {
                    let id = s.get_fullname().to_string();
                    if s.get_property_val_str("v") != Some("1") || s.get_port() < 1024 {
                        continue;
                    }
                    let Some(name) = s.get_property_val_str("name").filter(|s| valid_label(s))
                    else {
                        continue;
                    };
                    let Some(ip) = s
                        .get_addresses_v4()
                        .into_iter()
                        .find(|ip| allowed(&self.net, *ip))
                    else {
                        continue;
                    };
                    let encoded: String = (0..5)
                        .map_while(|i| s.get_property_val_str(&format!("c{i}")))
                        .collect();
                    let Ok(cert) = STANDARD.decode(encoded) else {
                        continue;
                    };
                    if cert.is_empty() || (self.peers.len() >= 64 && !self.peers.contains_key(&id))
                    {
                        continue;
                    }
                    let addr = SocketAddrV4::new(ip, s.get_port());
                    if self
                        .peers
                        .get(&id)
                        .is_some_and(|p| p.addr == addr && p.cert == cert && p.name == name)
                    {
                        continue;
                    }
                    self.peers.insert(
                        id,
                        Peer {
                            id: random_id(),
                            name: name.into(),
                            addr,
                            cert,
                        },
                    );
                }
                ServiceEvent::ServiceRemoved(_, id) => {
                    self.peers.remove(&id);
                }
                _ => {}
            }
        }
    }
    pub fn devices(&self) -> Vec<Peer> {
        let mut list: Vec<_> = self.peers.values().cloned().collect();
        list.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
        list
    }
}
#[test]
#[ignore = "Uses multicast on the loopback interface"]
fn bonjour_loopback() {
    let net = if_addrs::get_if_addrs()
        .unwrap()
        .into_iter()
        .find_map(|i| match i.addr {
            IfAddr::V4(a) if a.ip == Ipv4Addr::LOCALHOST => Some(a),
            _ => None,
        })
        .unwrap();
    let observer = Discovery::on(net.clone()).unwrap();
    let mut publisher = Discovery::on(net).unwrap();
    let (_, cert) = protocol::identity().unwrap();
    publisher.advertise(51001, &cert).unwrap();
    let deadline = Instant::now() + Duration::from_secs(12);
    loop {
        let event = observer
            .events
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap();
        if let ServiceEvent::ServiceResolved(s) = event {
            if s.get_property_val_str("name") != Some(publisher.name.as_str()) {
                continue;
            }
            let encoded: String = (0..5)
                .map_while(|i| s.get_property_val_str(&format!("c{i}")))
                .collect();
            assert_eq!(STANDARD.decode(encoded).unwrap(), cert);
            assert_eq!(s.get_port(), 51001);
            assert!(s.get_addresses_v4().contains(&Ipv4Addr::LOCALHOST));
            break;
        }
    }
    publisher.hide();
}

impl Drop for Discovery {
    fn drop(&mut self) {
        self.hide();
        let _ = self.daemon.stop_browse(SERVICE);
        let _ = self.daemon.shutdown();
    }
}
