use anyhow::{Result, bail};
use std::{net::Ipv4Addr, ptr::null};
use windows_sys::Win32::{
    Foundation::{ERROR_BUFFER_OVERFLOW, ERROR_NO_DATA, ERROR_SUCCESS},
    NetworkManagement::{IpHelper::*, Ndis::IfOperStatusUp},
    Networking::WinSock::{AF_INET, SOCKADDR_IN},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LinkKind {
    Ethernet,
    Usb,
    Wifi,
}

impl LinkKind {
    pub const PRIORITY: [Self; 3] = [Self::Ethernet, Self::Usb, Self::Wifi];

    pub fn adapter(self, adapters: &[Adapter]) -> Option<&Adapter> {
        adapters.iter().find(|a| a.kind == self)
    }

    pub fn best(adapters: &[Adapter]) -> Option<&Adapter> {
        Self::PRIORITY
            .into_iter()
            .find_map(|kind| kind.adapter(adapters))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Adapter {
    pub name: String,
    pub ip: Ipv4Addr,
    pub prefix: u8,
    pub speed: u64,
    pub kind: LinkKind,
}

impl Adapter {
    pub fn is_wifi(&self) -> bool {
        self.kind == LinkKind::Wifi
    }

    /// Compare stable endpoint identity, ignoring live PHY speed fluctuations.
    pub fn matches_endpoint(&self, other: &Self) -> bool {
        self.ip == other.ip
            && self.prefix == other.prefix
            && self.name == other.name
            && self.kind == other.kind
    }

    fn mask(&self) -> u32 {
        !u32::MAX.checked_shr(self.prefix as u32).unwrap_or(0)
    }

    pub fn broadcast(&self) -> Ipv4Addr {
        Ipv4Addr::from(u32::from(self.ip) | !self.mask())
    }

    pub fn contains(&self, addr: Ipv4Addr) -> bool {
        let mask = self.mask();
        (u32::from(addr) & mask) == (u32::from(self.ip) & mask)
    }

    pub fn speed_label(&self) -> String {
        match self.speed {
            0 | u64::MAX => String::new(),
            n if n >= 1_000_000_000 && n.is_multiple_of(1_000_000_000) => {
                format!("{} Gbps", n / 1_000_000_000)
            }
            n if n >= 1_000_000_000 => format!("{:.1} Gbps", n as f64 / 1e9),
            n if n >= 1_000_000 => format!("{} Mbps", n / 1_000_000),
            n => format!("{} Kbps", n / 1_000),
        }
    }

    pub fn summary(&self) -> String {
        let speed = self.speed_label();
        if speed.is_empty() {
            self.name.clone()
        } else {
            format!("{} · {speed}", self.name)
        }
    }
}

unsafe fn pwstr_to_string(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0;
    unsafe {
        while *ptr.add(len) != 0 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
    }
}

const VIRTUAL_TOKENS: &[&str] = &[
    "vethernet",
    "vmware",
    "virtualbox",
    "loopback",
    "tailscale",
    "wireguard",
    "zerotier",
    "wintun",
    "tap-windows",
    "hyper-v",
    "wsl",
    "docker",
    "nordlynx",
    "hamachi",
    "wi-fi direct",
    "hosted network",
];

pub fn list() -> Result<Vec<Adapter>> {
    let mut result = vec![];
    let mut size = 16384u32;
    let mut buffer: Vec<u64> = vec![];
    // GetAdaptersAddresses builds a linked list in a caller-owned, aligned buffer.
    // Copy the IPv4 data and names while that buffer is alive.
    unsafe {
        let mut attempts = 0;
        loop {
            attempts += 1;
            if attempts > 8 {
                bail!("Windows adapter table kept resizing");
            }
            buffer.resize((size as usize).div_ceil(8), 0);
            match GetAdaptersAddresses(
                AF_INET as u32,
                GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER,
                null(),
                buffer.as_mut_ptr().cast(),
                &mut size,
            ) {
                ERROR_SUCCESS => break,
                ERROR_BUFFER_OVERFLOW => {
                    if size == 0 {
                        return Ok(result);
                    }
                    continue;
                }
                ERROR_NO_DATA => return Ok(result),
                n => return Err(std::io::Error::from_raw_os_error(n as i32).into()),
            }
        }
        if buffer.is_empty()
            || (size as usize) < size_of::<IP_ADAPTER_ADDRESSES_LH>()
            || buffer.len() * size_of::<u64>() < size_of::<IP_ADAPTER_ADDRESSES_LH>()
        {
            return Ok(result);
        }
        let mut next = buffer.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        while let Some(adapter) = next.as_ref() {
            next = adapter.Next;
            if adapter.OperStatus != IfOperStatusUp
                || !matches!(adapter.IfType, IF_TYPE_ETHERNET_CSMACD | IF_TYPE_IEEE80211)
            {
                continue;
            }
            let name = pwstr_to_string(adapter.FriendlyName);
            let description = pwstr_to_string(adapter.Description).to_lowercase();
            let lower_name = name.to_lowercase();
            if VIRTUAL_TOKENS
                .iter()
                .any(|s| lower_name.contains(s) || description.contains(s))
            {
                continue;
            }
            let kind = if adapter.IfType == IF_TYPE_IEEE80211 {
                LinkKind::Wifi
            } else if ["thunderbolt", "usb4", "usb 4"]
                .iter()
                .any(|tok| description.contains(tok) || lower_name.contains(tok))
            {
                LinkKind::Usb
            } else {
                LinkKind::Ethernet
            };
            let mut addr = adapter.FirstUnicastAddress;
            while let Some(entry) = addr.as_ref() {
                addr = entry.Next;
                if entry.Address.iSockaddrLength < size_of::<SOCKADDR_IN>() as i32
                    || entry.Address.lpSockaddr.is_null()
                {
                    continue;
                }
                // lpSockaddr is *mut SOCKADDR (2-byte aligned); read_unaligned avoids
                // 4-byte alignment UB when interpreting it as SOCKADDR_IN.
                let sock = std::ptr::read_unaligned(entry.Address.lpSockaddr.cast::<SOCKADDR_IN>());
                if sock.sin_family != AF_INET {
                    continue;
                }
                let ip = Ipv4Addr::from(sock.sin_addr.S_un.S_addr.to_ne_bytes());
                if ip.is_loopback()
                    || ip.is_unspecified()
                    // A Wi-Fi adapter with only a link-local address is not
                    // connected to a network; wired adapters may legitimately
                    // use link-local addressing for a direct cable link.
                    || (kind == LinkKind::Wifi && ip.is_link_local())
                    || entry.OnLinkPrefixLength == 0
                    || entry.OnLinkPrefixLength > 32
                {
                    continue;
                }
                result.push(Adapter {
                    name: name.clone(),
                    ip,
                    prefix: entry.OnLinkPrefixLength,
                    speed: adapter.TransmitLinkSpeed,
                    kind,
                });
            }
        }
    }
    result.sort_by_key(|a| {
        let speed = if a.speed == u64::MAX { 0 } else { a.speed };
        (a.is_wifi(), std::cmp::Reverse(speed))
    });
    Ok(result)
}
