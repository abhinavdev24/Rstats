//! Network traffic, and details about the connection for the Network tab.

use super::cf::{cfstr, items, string, value, Owned, Text, BLANK};
use crate::fmt;
use crate::sys::*;
use core::ffi::{c_char, c_void, CStr};
use core::ptr::null;

/// Physical interfaces to add up: en0 to en7. VPN traffic passes through one of these too, so
/// counting tunnels as well would count it twice.
const INTERFACES: usize = 8;

pub struct Traffic {
    index: [u32; INTERFACES],
    age: u32,
    before: [(f64, f64); INTERFACES],
}
impl Traffic {
    pub const NEW: Traffic =
        Traffic { index: [0; INTERFACES], age: 0, before: [(0.0, 0.0); INTERFACES] };

    /// Bytes sent and received since the last call.
    pub fn read(&mut self) -> (f64, f64) {
        if self.age % 15 == 0 {
            for i in 0..INTERFACES {
                let index = unsafe { if_nametoindex(fmt!(c"en%d", i as i32).p()) };
                if index != self.index[i] {
                    (self.index[i], self.before[i]) = (index, counters(index).unwrap_or_default());
                }
            }
        }
        self.age = self.age.wrapping_add(1);
        let (mut up, mut down) = (0.0, 0.0);
        for i in 0..INTERFACES {
            if let Some(now) = counters(self.index[i]) {
                let before = core::mem::replace(&mut self.before[i], now);
                // A counter that went backwards was reset.
                if now.0 >= before.0 && now.1 >= before.1 {
                    up += now.0 - before.0;
                    down += now.1 - before.1;
                }
            }
        }
        (up, down)
    }
}

/// Total bytes sent and received by one interface.
fn counters(index: u32) -> Option<(f64, f64)> {
    const CTL_NET: i32 = 4;
    const PF_ROUTE: i32 = 17;
    const NET_RT_IFLIST2: i32 = 6;
    const RTM_IFINFO2: u8 = 18;
    // Offsets in if_msghdr2, which starts the reply.
    const TYPE: usize = 3;
    const RECEIVED: usize = 32 + 64;
    const SENT: usize = 32 + 72;
    if index == 0 {
        return None;
    }
    let mib = [CTL_NET, PF_ROUTE, 0, 0, NET_RT_IFLIST2, index as i32];
    let mut reply = [0u8; 4096];
    let mut n = reply.len();
    let r = unsafe { sysctl(mib.as_ptr(), 6, reply.as_mut_ptr().cast(), &mut n, null(), 0) };
    if r != 0 || n < SENT + 8 || reply[TYPE] != RTM_IFINFO2 {
        return None;
    }
    let read = |at: usize| u64::from_le_bytes(reply[at..at + 8].try_into().unwrap_or_default()) as f64;
    Some((read(SENT), read(RECEIVED)))
}

/// The connection in use.
#[derive(Clone, Copy)]
pub struct Details {
    /// Such as `Wi-Fi (en0)`.
    pub title: Text,
    pub up: bool,
    pub mac: Text,
    pub ip: Text,
    name: Text,
}

fn set(out: &mut Text, value: *const c_char) {
    unsafe { snprintf(out.as_mut_ptr(), out.len(), c"%s".as_ptr(), value) };
}
fn same(a: *const c_char, b: *const c_char) -> bool {
    unsafe { strcmp(a, b) == 0 }
}

impl Details {
    /// None if there is no connection.
    pub fn read() -> Option<Details> {
        let blank = BLANK;
        let mut d = Details { title: blank, up: false, mac: blank, ip: blank, name: blank };
        let state = Owned(unsafe {
            SCDynamicStoreCopyValue(null(), cfstr(c"State:/Network/Global/IPv4").0)
        });
        string(value(state.0, cfstr(c"PrimaryInterface").0), &mut d.name);
        // With a VPN the primary interface is a tunnel. Show the physical one below it instead.
        if d.name[0] as u8 != b'e' {
            d.name = blank;
        }
        d.read_addresses();
        if d.name[0] == 0 {
            return None;
        }
        d.read_title();
        Some(d)
    }

    /// Fills in the addresses, choosing the first connected interface if none is set.
    fn read_addresses(&mut self) {
        const UP_AND_RUNNING: u32 = 0x1 | 0x40;
        const AF_INET: u8 = 2;
        // Offsets in ifaddrs.
        const NAME: usize = 8;
        const FLAGS: usize = 16;
        const ADDRESS: usize = 24;
        unsafe {
            let mut list = NIL;
            if getifaddrs(&mut list) != 0 {
                return;
            }
            let field = |e: Id, at: usize| *(e.cast::<u8>().add(at) as *const *const c_void);
            let mut e = list;
            while !e.is_null() {
                let name = field(e, NAME) as *const c_char;
                let up = *(e.cast::<u8>().add(FLAGS) as *const u32) & UP_AND_RUNNING == UP_AND_RUNNING;
                let address = field(e, ADDRESS) as *const u8;
                if !address.is_null() && *address.add(1) == AF_INET {
                    let physical = *name as u8 == b'e' && *name.add(1) as u8 == b'n';
                    if up && physical && self.name[0] == 0 {
                        set(&mut self.name, name);
                    }
                    if same(name, self.name.as_ptr()) && self.ip[0] == 0 {
                        self.up = up;
                        inet_ntop(2, address.add(4).cast(), self.ip.as_mut_ptr(), self.ip.len() as u32);
                    }
                }
                e = field(e, 0) as Id;
            }
            freeifaddrs(list);
        }
    }

    /// The display name and physical address. The address in `getifaddrs` is hidden by macOS.
    fn read_title(&mut self) {
        let mut kind = BLANK;
        unsafe {
            let all = Owned(SCNetworkInterfaceCopyAll());
            for i in items(all.0) {
                let mut name = BLANK;
                string(SCNetworkInterfaceGetBSDName(i), &mut name);
                if same(name.as_ptr(), self.name.as_ptr()) {
                    string(SCNetworkInterfaceGetLocalizedDisplayName(i), &mut kind);
                    string(SCNetworkInterfaceGetHardwareAddressString(i), &mut self.mac);
                }
            }
            let (f, out) = (c"%s (%s)".as_ptr(), self.title.as_mut_ptr());
            if kind[0] != 0 {
                snprintf(out, 64, f, kind.as_ptr(), self.name.as_ptr());
            } else {
                self.title = self.name;
            }
        }
    }
}

/// A public address and its country, from Cloudflare's reply.
#[derive(Clone, Copy, PartialEq)]
pub struct Public {
    pub ip: Text,
    pub country: [c_char; 3],
}
impl Public {
    pub const NONE: Public = Public { ip: [0; 64], country: [0; 3] };
    /// Takes in one line, such as `ip=192.0.2.1` or `loc=US`.
    pub fn line(&mut self, line: &[u8]) {
        let copy = |out: &mut [c_char], v: &[u8]| {
            let valid = |c: &u8| c.is_ascii_alphanumeric() || *c == b'.' || *c == b':';
            if v.len() < out.len() && v.iter().all(valid) {
                out.fill(0);
                out.iter_mut().zip(v).for_each(|(o, c)| *o = *c as c_char);
            }
        };
        if let Some(v) = line.strip_prefix(b"ip=") {
            copy(&mut self.ip, v);
        } else if let Some(v) = line.strip_prefix(b"loc=") {
            copy(&mut self.country, v);
        }
    }
}

/// Where to ask for the public IPv4 and IPv6 address.
pub const LOOKUPS: [&CStr; 2] =
    [c"https://1.1.1.1/cdn-cgi/trace", c"https://[2606:4700:4700::1111]/cdn-cgi/trace"];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn public_address_lines() {
        let mut p = Public::NONE;
        for l in ["fl=1", "ip=2001:db8::1", "loc=US", "tls=TLSv1.3"] {
            p.line(l.as_bytes());
        }
        let text = |b: &[c_char]| b.iter().take_while(|c| **c != 0).map(|c| *c as u8 as char).collect::<String>();
        assert_eq!((text(&p.ip).as_str(), text(&p.country).as_str()), ("2001:db8::1", "US"));
        p.line(b"loc=TOOLONG");
        p.line(b"ip=<script>");
        assert_eq!((text(&p.ip).as_str(), text(&p.country).as_str()), ("2001:db8::1", "US"));
    }
}
