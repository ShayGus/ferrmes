//! `ipaddress`. The crate `ipnet` has the networks. The lists of networks are those of Python 3.14.

use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    sync::LazyLock,
};

use futures_util::future::BoxFuture;
use ipnet::IpNet;

use crate::prelude::*;

const PRIVATE: &[&str] = &[
    "0.0.0.0/8",
    "10.0.0.0/8",
    "127.0.0.0/8",
    "169.254.0.0/16",
    "172.16.0.0/12",
    "192.0.0.0/24",
    "192.0.0.170/31",
    "192.0.2.0/24",
    "192.168.0.0/16",
    "198.18.0.0/15",
    "198.51.100.0/24",
    "203.0.113.0/24",
    "240.0.0.0/4",
    "255.255.255.255/32",
    "::1/128",
    "::/128",
    "::ffff:0:0/96",
    "64:ff9b:1::/48",
    "100::/64",
    "2001::/23",
    "2001:db8::/32",
    "2002::/16",
    "3fff::/20",
    "fc00::/7",
    "fe80::/10",
];
const NOT_PRIVATE: &[&str] = &[
    "192.0.0.9/32",
    "192.0.0.10/32",
    "2001:1::1/128",
    "2001:1::2/128",
    "2001:3::/32",
    "2001:4:112::/48",
    "2001:20::/28",
    "2001:30::/28",
];
const RESERVED: &[&str] = &[
    "240.0.0.0/4",
    "::/8",
    "100::/8",
    "200::/7",
    "400::/6",
    "800::/5",
    "1000::/4",
    "4000::/3",
    "6000::/3",
    "8000::/3",
    "A000::/3",
    "C000::/3",
    "E000::/4",
    "F000::/5",
    "F800::/6",
    "FE00::/9",
];
const SHARED: &[&str] = &["100.64.0.0/10"];

struct Lists {
    private: Vec<IpNet>,
    not_private: Vec<IpNet>,
    reserved: Vec<IpNet>,
    shared: Vec<IpNet>,
}

static LISTS: LazyLock<Lists> = LazyLock::new(|| {
    let read = |all: &[&str]| all.iter().filter_map(|text| text.parse().ok()).collect();
    Lists {
        private: read(PRIVATE),
        not_private: read(NOT_PRIVATE),
        reserved: read(RESERVED),
        shared: read(SHARED),
    }
});

fn is_in(all: &[IpNet], address: IpAddr) -> bool {
    all.iter().any(|network| network.contains(&address))
}

struct Address {
    ip: IpAddr,
    /// The network card of an IPv6 address: `eth0` in `fe80::1%eth0`.
    scope: Option<String>,
}

fn version_of(ip: IpAddr) -> u8 {
    if ip.is_ipv4() { 4 } else { 6 }
}

fn address(ip: IpAddr) -> Val {
    Val::object(Address { ip, scope: None })
}

impl Address {
    /// `None` when the text is no address.
    fn read(text: &str) -> Option<Self> {
        if let Ok(ip) = text.parse::<Ipv4Addr>() {
            return Some(Self {
                ip: ip.into(),
                scope: None,
            });
        }
        let (text, scope) = match text.split_once('%') {
            Some((_, scope)) if scope.is_empty() || scope.contains('%') => return None,
            Some((text, scope)) => (text, Some(scope.to_owned())),
            None => (text, None),
        };
        let ip = text.parse::<Ipv6Addr>().ok()?.into();
        Some(Self { ip, scope })
    }

    fn shown(&self) -> String {
        let scope = self.scope.as_ref().map(|scope| format!("%{scope}"));
        format!("{}{}", self.ip, scope.unwrap_or_default())
    }

    /// The IPv4 address that is inside of an IPv6 address.
    fn mapped(&self) -> Option<IpAddr> {
        match self.ip {
            IpAddr::V4(_) => None,
            IpAddr::V6(ip) => ip.to_ipv4_mapped().map(IpAddr::V4),
        }
    }

    fn exploded(&self) -> String {
        match self.ip {
            IpAddr::V4(ip) => ip.to_string(),
            IpAddr::V6(ip) => {
                if let Some(short) = ip.to_ipv4_mapped() {
                    return format!("0000:0000:0000:0000:0000:ffff:{short}");
                }
                let parts = ip.segments().map(|part| format!("{part:04x}"));
                let scope = self.scope.as_ref().map(|scope| format!("%{scope}"));
                parts.join(":") + &scope.unwrap_or_default()
            }
        }
    }

    fn packed(&self) -> Vec<u8> {
        match self.ip {
            IpAddr::V4(ip) => ip.octets().to_vec(),
            IpAddr::V6(ip) => ip.octets().to_vec(),
        }
    }
}

impl Object for Address {
    fn class(&self) -> &str {
        match self.ip {
            IpAddr::V4(_) => "ipaddress:IPv4Address",
            IpAddr::V6(_) => "ipaddress:IPv6Address",
        }
    }

    fn get(&self, name: &str) -> Option<Val> {
        // Python looks at the address inside of an IPv6 address, except for these.
        let ip = match name {
            "is_reserved" | "is_multicast" | "is_loopback" | "is_private" | "is_global"
            | "is_unspecified" | "is_link_local" => self.mapped().unwrap_or(self.ip),
            _ => self.ip,
        };
        let is_private = || is_in(&LISTS.private, ip) && !is_in(&LISTS.not_private, ip);
        Some(match name {
            "version" => version_of(ip).into(),
            "max_prefixlen" => (if ip.is_ipv4() { 32 } else { 128 }).into(),
            "compressed" => self.shown().into(),
            "exploded" => self.exploded().into(),
            "packed" => self.packed().into(),
            "is_loopback" => ip.is_loopback().into(),
            "is_unspecified" => ip.is_unspecified().into(),
            "is_multicast" => ip.is_multicast().into(),
            "is_link_local" => match ip {
                IpAddr::V4(ip) => ip.is_link_local(),
                IpAddr::V6(ip) => ip.is_unicast_link_local(),
            }
            .into(),
            "is_private" => is_private().into(),
            "is_global" => (!is_private() && !is_in(&LISTS.shared, ip)).into(),
            "is_reserved" => is_in(&LISTS.reserved, ip).into(),
            "scope_id" if self.ip.is_ipv6() => self.scope.clone().into(),
            "ipv4_mapped" => self.mapped().map(address).into(),
            _ => return None,
        })
    }

    fn has(&self, name: &str) -> bool {
        name == "__int__"
    }

    fn text(&self) -> Option<String> {
        Some(self.shown())
    }

    fn repr(&self) -> Option<String> {
        let version = version_of(self.ip);
        Some(format!("IPv{version}Address('{}')", self.shown()))
    }

    fn key(&self) -> Option<Val> {
        let scope = self.scope.clone();
        Some(Val::tuple([
            self.class().into(),
            self.packed().into(),
            scope.into(),
        ]))
    }
}

struct Network(IpNet);

impl Object for Network {
    fn class(&self) -> &str {
        match self.0 {
            IpNet::V4(_) => "ipaddress:IPv4Network",
            IpNet::V6(_) => "ipaddress:IPv6Network",
        }
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "version" => version_of(self.0.network()).into(),
            "prefixlen" => self.0.prefix_len().into(),
            "network_address" => address(self.0.network()),
            "broadcast_address" => address(self.0.broadcast()),
            "netmask" => address(self.0.netmask()),
            "with_prefixlen" | "compressed" => self.0.to_string().into(),
            _ => return None,
        })
    }

    fn has(&self, name: &str) -> bool {
        name == "__contains__"
    }

    fn text(&self) -> Option<String> {
        Some(self.0.to_string())
    }

    fn repr(&self) -> Option<String> {
        let version = version_of(self.0.network());
        Some(format!("IPv{version}Network('{}')", self.0))
    }

    fn key(&self) -> Option<Val> {
        Some(Val::tuple([self.class().into(), self.0.to_string().into()]))
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name != "__contains__" {
                return Err(Error::no_field(self.class(), name));
            }
            let other = args.need(0, "other")?.as_object::<Address>();
            Ok(other.is_some_and(|other| self.0.contains(&other.ip)).into())
        })
    }
}

/// An address from a number or from its bytes. The kind tells which one Python allows.
fn from_number(value: &Val) -> Option<IpAddr> {
    if let Some(number) = value.int() {
        return match u32::try_from(number) {
            Ok(number) => Some(Ipv4Addr::from(number).into()),
            Err(_) => u128::try_from(number)
                .ok()
                .map(|number| Ipv6Addr::from(number).into()),
        };
    }
    let bytes = value.bytes()?;
    let short = <[u8; 4]>::try_from(bytes).map(IpAddr::from).ok();
    short.or_else(|| <[u8; 16]>::try_from(bytes).map(IpAddr::from).ok())
}

fn ip_address(args: &Args, version: Option<u8>) -> Result<Val> {
    let given = args.need(0, "address")?;
    if let Some(known) = given.as_object::<Address>() {
        let scope = known.scope.clone();
        return Ok(Val::object(Address {
            ip: known.ip,
            scope,
        }));
    }
    let read = match text_of(given) {
        Some(text) => Address::read(&text),
        None => from_number(given).map(|ip| Address { ip, scope: None }),
    };
    let read = read.filter(|read| version.is_none_or(|version| version_of(read.ip) == version));
    read.map(Val::object).ok_or_else(|| match version {
        None => {
            let shown = given.repr();
            value_error(format!(
                "{shown} does not appear to be an IPv4 or IPv6 address"
            ))
        }
        Some(version) => Error::new(
            "ipaddress:AddressValueError",
            format!("{} is no IPv{version} address", given.repr()),
        ),
    })
}

/// `10.0.0.0/8`, `10.0.0.0/255.0.0.0`, or an address alone.
fn read_network(text: &str) -> Option<IpNet> {
    let (ip, size) = match text.split_once('/') {
        Some((ip, size)) => (ip, Some(size)),
        None => (text, None),
    };
    let ip: IpAddr = ip.parse().ok()?;
    match size {
        None => Some(ip.into()),
        Some(size) if size.bytes().all(|digit| digit.is_ascii_digit()) => {
            IpNet::new(ip, size.parse().ok()?).ok()
        }
        Some(mask) => {
            let mask: Ipv4Addr = mask.parse().ok()?;
            // A mask such as 0.0.0.255 counts the other bits.
            let is_host = ipnet::ip_mask_to_prefix(mask.into()).is_err();
            let mask = if is_host {
                Ipv4Addr::from(!u32::from(mask))
            } else {
                mask
            };
            IpNet::with_netmask(ip, mask.into()).ok()
        }
    }
}

fn ip_network(args: &Args) -> Result<Val> {
    let given = args.need(0, "address")?;
    if let Some(known) = given.as_object::<Network>() {
        return Ok(Val::object(Network(known.0)));
    }
    let read = match (text_of(given), given.as_object::<Address>()) {
        (Some(text), _) => read_network(&text),
        (_, Some(known)) => Some(known.ip.into()),
        _ => from_number(given).map(IpNet::from),
    };
    let shown = given.repr();
    let read = read.ok_or_else(|| {
        value_error(format!(
            "{shown} does not appear to be an IPv4 or IPv6 network"
        ))
    })?;
    if args.flag(1, "strict", true) && read.addr() != read.network() {
        return Err(value_error(format!(
            "{} has host bits set",
            given.to_text()
        )));
    }
    Ok(Val::object(Network(read.trunc())))
}

pub(crate) static NAMES: Names = &[
    (
        "ipaddress:ip_address",
        quick!(|args: &Args| ip_address(args, None)),
    ),
    (
        "ipaddress:IPv4Address",
        class!(&[], quickly!(|args: &Args| ip_address(args, Some(4)))),
    ),
    (
        "ipaddress:IPv6Address",
        class!(&[], quickly!(|args: &Args| ip_address(args, Some(6)))),
    ),
    ("ipaddress:ip_network", quick!(ip_network)),
    ("ipaddress:IPv4Network", class!(&[], quickly!(ip_network))),
    ("ipaddress:IPv6Network", class!(&[], quickly!(ip_network))),
    (
        "ipaddress:AddressValueError",
        Native::Error(&["builtins:ValueError"]),
    ),
    (
        "ipaddress:NetmaskValueError",
        Native::Error(&["builtins:ValueError"]),
    ),
];
