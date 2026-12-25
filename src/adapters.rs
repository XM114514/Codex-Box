use serde::Serialize;
use std::{net::Ipv4Addr, ptr::null_mut};
use windows_sys::Win32::{
    NetworkManagement::IpHelper::*,
    Networking::WinSock::{AF_INET, SOCKADDR_IN, SOCKET_ADDRESS},
    UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN},
};

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Adapter {
    pub ip: Ipv4Addr,
    pub prefix: u8,
    pub mac: String,
    pub name: String,
    pub label: String,
    pub kind: &'static str,
    pub gateway: bool,
}
impl Adapter {
    pub fn contains(&self, ip: Ipv4Addr) -> bool {
        #[cfg(test)]
        if self.ip.is_loopback() {
            return self.ip == ip;
        }
        let mask = u32::MAX << (32 - self.prefix);
        ip.is_private() && (ip.to_bits() & mask) == (self.ip.to_bits() & mask)
    }
}
fn ip4(addr: &SOCKET_ADDRESS) -> Option<Ipv4Addr> {
    if addr.lpSockaddr.is_null() || addr.iSockaddrLength < size_of::<SOCKADDR_IN>() as i32 {
        return None;
    }
    // The pointer is owned by the IP Helper buffer and is used only during enumeration.
    let sin = unsafe { &*addr.lpSockaddr.cast::<SOCKADDR_IN>() };
    (sin.sin_family == AF_INET)
        .then(|| Ipv4Addr::from(unsafe { sin.sin_addr.S_un.S_addr }.to_ne_bytes()))
}
fn wide(s: *const u16) -> String {
    if s.is_null() {
        return String::new();
    }
    unsafe {
        let mut n = 0;
        while *s.add(n) != 0 {
            n += 1
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(s, n))
    }
}

pub fn adapters() -> Vec<Adapter> {
    let mut out = vec![];
    let mut bytes = 16384u32;
    for _ in 0..3 {
        let mut buf = vec![0u64; (bytes as usize).div_ceil(8)];
        let mut ptr = buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        // The API fills an aligned buffer with linked lists whose lifetimes end at drop(buf).
        unsafe {
            let status = GetAdaptersAddresses(
                AF_INET as u32,
                GAA_FLAG_INCLUDE_GATEWAYS,
                null_mut(),
                ptr,
                &mut bytes,
            );
            if status == 111 {
                continue;
            }
            if status != 0 {
                break;
            }
            while !ptr.is_null() {
                let a = &*ptr;
                ptr = a.Next;
                if a.OperStatus != 1 || !matches!(a.IfType, 6 | 71) || a.PhysicalAddressLength != 6
                {
                    continue;
                }
                let name = wide(a.FriendlyName);
                let label = wide(a.Description);
                let lower = format!("{name} {label}").to_lowercase();
                if [
                    "virtual",
                    "vpn",
                    "vmware",
                    "hyper-v",
                    "loopback",
                    "tap-",
                    "tunnel",
                    "虚拟",
                    "zerotier",
                    "tailscale",
                ]
                .iter()
                .any(|s| lower.contains(s))
                {
                    continue;
                }
                let hw = &a.PhysicalAddress[..6];
                if hw[0] & 1 != 0 || hw.iter().all(|v| *v == 0) {
                    continue;
                }
                let mac = hw
                    .iter()
                    .map(|v| format!("{v:02X}"))
                    .collect::<Vec<_>>()
                    .join(":");
                let gateway = !a.FirstGatewayAddress.is_null();
                let mut p = a.FirstUnicastAddress;
                while !p.is_null() {
                    let u = &*p;
                    p = u.Next;
                    let Some(ip) = ip4(&u.Address) else { continue };
                    if !ip.is_private()
                        || !(1..=30).contains(&u.OnLinkPrefixLength)
                        || u.DadState != 4
                    {
                        continue;
                    }
                    out.push(Adapter {
                        ip,
                        prefix: u.OnLinkPrefixLength,
                        mac: mac.clone(),
                        label: label.clone(),
                        name: name.clone(),
                        kind: if a.IfType == 6 { "以太网" } else { "Wi-Fi" },
                        gateway,
                    });
                }
            }
        }
        break;
    }
    out.sort_by_key(|n| (!n.gateway, n.kind != "以太网", n.ip));
    out
}

pub fn display() -> String {
    unsafe {
        format!(
            "{} × {}",
            GetSystemMetrics(SM_CXSCREEN),
            GetSystemMetrics(SM_CYSCREEN)
        )
    }
}

#[cfg(test)]
pub fn sample() -> Adapter {
    Adapter {
        ip: Ipv4Addr::new(192, 168, 1, 2),
        prefix: 24,
        mac: "02:12:34:56:78:9A".into(),
        name: "LAN".into(),
        label: "LAN".into(),
        kind: "以太网",
        gateway: true,
    }
}
