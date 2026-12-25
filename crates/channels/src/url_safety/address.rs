//! Address classes used by Python 3.14 ipaddress and Hermes v1.0.8.
//! See test-kit/HERMES-LICENSE for the Hermes MIT notice.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use ipnet::IpNet;
use tracing::warn;

use super::LOG;

const fn v4(bytes: [u8; 4], prefix: u8) -> IpNet {
    IpNet::new_assert(IpAddr::V4(Ipv4Addr::from_octets(bytes)), prefix)
}
const fn v6(first: u16, prefix: u8) -> IpNet {
    IpNet::new_assert(
        IpAddr::V6(Ipv6Addr::new(first, 0, 0, 0, 0, 0, 0, 0)),
        prefix,
    )
}

const PROTECTED: [IpNet; 11] = [
    v4([0, 0, 0, 0], 32),
    v4([127, 0, 0, 0], 8),
    v4([10, 0, 0, 0], 8),
    v4([172, 16, 0, 0], 12),
    v4([192, 168, 0, 0], 16),
    v4([169, 254, 0, 0], 16),
    v4([100, 64, 0, 0], 10),
    v6(0, 128),
    IpNet::new_assert(IpAddr::V6(Ipv6Addr::LOCALHOST), 128),
    v6(0xfc00, 7),
    v6(0xfe80, 10),
];

pub(super) fn range(raw: &str) -> Option<IpNet> {
    let value = raw.trim();
    let net = value
        .parse::<IpNet>()
        .map(|net| net.trunc())
        .ok()
        .or_else(|| value.parse::<IpAddr>().ok().map(IpNet::from));
    let Some(network) = net else {
        warn!(target:LOG,"Ignoring unparseable security.fake_ip_ranges entry: {}",crate::python::str_repr(raw));
        return None;
    };
    if let Some(clash) = PROTECTED
        .iter()
        .find(|item| item.contains(&network) || network.contains(*item))
    {
        warn!(target:LOG,"Ignoring security.fake_ip_ranges entry {}: it overlaps {clash}, which stays blocked",crate::python::str_repr(raw));
        return None;
    }
    Some(network)
}

fn embedded(ip: IpAddr) -> IpAddr {
    if let IpAddr::V6(v6) = ip
        && matches!(
            v6.segments()[..6],
            [0, 0, 0, 0, 0, 0xffff] | [0, 0, 0, 0, 0xffff, 0] | [0x64, 0xff9b, 0, 0, 0, 0]
        )
    {
        return IpAddr::V4(extract(v6, 96));
    }
    ip
}

fn extract(ip: Ipv6Addr, prefix: usize) -> Ipv4Addr {
    let bytes = ip.octets();
    let mut result = [0u8; 4];
    for (index, out) in result.iter_mut().enumerate() {
        let position = prefix / 8 + index;
        *out = bytes[position + usize::from(prefix < 96 && position >= 8)];
    }
    Ipv4Addr::from(result)
}

fn metadata_v4(ip: Ipv4Addr) -> bool {
    ip.is_link_local() || ip.octets() == [100, 100, 100, 200]
}

/// This restriction also applies to profiles that permit private addresses.
fn metadata(ip: IpAddr) -> bool {
    let ip = embedded(ip);
    let IpAddr::V6(ip) = ip else {
        return matches!(ip,IpAddr::V4(ip) if metadata_v4(ip));
    };
    match ip.segments() {
        [0xfd00, 0xec2, 0, 0, 0, 0, 0, 0x254] => true,
        [0x2002, _, _, ..] => metadata_v4(extract(ip, 16)),
        [0x2001, 0, ..] => metadata_v4(extract(ip, 32)) || metadata_v4(!extract(ip, 96)),
        [0, 0, 0, 0, 0, 0, ..] => metadata_v4(extract(ip, 96)),
        [0x64, 0xff9b, 1, ..] => [48, 56, 64, 96]
            .into_iter()
            .any(|bits| metadata_v4(extract(ip, bits))),
        _ => false,
    }
}

fn internal(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [first, second, third, last] = ip.octets();
            ip.is_loopback()
                || ip.is_private()
                || ip.is_link_local()
                || ip.is_documentation()
                || first == 0
                || first >= 224
                || first == 100 && (64..128).contains(&second)
                || first == 198 && matches!(second, 18 | 19)
                || [first, second, third] == [192, 0, 0] && !matches!(last, 9 | 10)
        }
        IpAddr::V6(ip) => match ip.segments() {
            [0x2001, 1, 0, 0, 0, 0, 0, 1 | 2]
            | [0x2001, 3 | 0x30..=0x3f, ..]
            | [0x2001, 4, 0x112, ..] => false,
            [0x2001, 0..=0x1ff | 0xdb8, ..] | [0x2002, ..] | [0x3fff, 0..=0xfff, ..] => true,
            [0x2000..=0x3fff, ..] => false,
            _ => true,
        },
    }
}

pub(super) fn reason<'a>(
    ip: IpAddr,
    allow_private: bool,
    ranges: impl FnOnce() -> &'a [IpNet],
) -> Option<&'static str> {
    if metadata(ip) {
        return Some("cloud metadata address");
    }
    let inner = embedded(ip);
    if allow_private || !internal(inner) {
        return None;
    }
    let also_v6 = matches!(ip,IpAddr::V6(addr) if matches!(addr.segments(),[0x64,0xff9b,0,0,0,0,..]))
        && !PROTECTED.iter().any(|net| net.contains(&inner));
    if ranges()
        .iter()
        .any(|net| net.contains(&inner) || also_v6 && net.contains(&ip))
    {
        return None;
    }
    Some("private/internal address")
}
