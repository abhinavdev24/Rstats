//! Checks the connection by sending a ping to 1.1.1.1. Runs only while the Network tab is open.

use crate::history::{self, clock};
use crate::sys::*;
use core::ffi::c_void;

const ADDRESS: [u8; 4] = [1, 1, 1, 1];
/// Seconds to wait for a reply.
const PATIENCE: f64 = 1.5;
/// Marks our packets, next to the sequence number.
const MARK: [u8; 8] = *b"rstats\0\0";

pub struct Ping {
    source: Id,
    fd: i32,
    sequence: u16,
    /// When the last ping was sent, or 0 if it has been answered.
    sent: f64,
    /// Milliseconds.
    pub latency: Option<f64>,
    pub jitter: Option<f64>,
    pub online: Option<bool>,
}

/// The open connection, for the reply handler. Only used on the main thread.
static mut OPEN: *mut Ping = core::ptr::null_mut();

/// The checksum used by ICMP: the sum of all 16-bit words, folded and inverted.
fn checksum(packet: &[u8]) -> u16 {
    let mut sum: u32 = packet.as_chunks::<2>().0.iter().map(|w| u16::from_be_bytes(*w) as u32).sum();
    while sum >> 16 != 0 {
        sum = (sum & 0xFFFF) + (sum >> 16);
    }
    !sum as u16
}

fn packet(sequence: u16) -> [u8; 16] {
    let mut p = [0; 16];
    p[0] = 8; // echo request
    p[6..8].copy_from_slice(&sequence.to_be_bytes());
    p[8..].copy_from_slice(&MARK);
    let sum = checksum(&p);
    p[2..4].copy_from_slice(&sum.to_be_bytes());
    p
}

/// The sequence number of a reply to one of our pings. `data` starts with the IP header.
fn reply(data: &[u8]) -> Option<u16> {
    let header = (data.first()? & 0xF) as usize * 4;
    let icmp = data.get(header..header + 16)?;
    (icmp[0] == 0 && icmp[8..] == MARK).then(|| u16::from_be_bytes([icmp[6], icmp[7]]))
}

impl Ping {
    pub const CLOSED: Ping =
        Ping { source: NIL, fd: -1, sequence: 0, sent: 0.0, latency: None, jitter: None, online: None };

    /// Must be called before `send`, on a value that stays where it is until `close`.
    pub fn open(&mut self) {
        const AF_INET: i32 = 2;
        const SOCK_DGRAM: i32 = 2;
        const IPPROTO_ICMP: i32 = 1;
        history::add_check(history::UNKNOWN);
        unsafe {
            self.fd = socket(AF_INET, SOCK_DGRAM, IPPROTO_ICMP);
            if self.fd < 0 {
                return;
            }
            self.source = watch(self.fd, 0, received);
            OPEN = self;
        }
    }

    pub fn close(&mut self) {
        if !self.source.is_null() {
            unwatch(self.source);
            self.source = NIL;
        }
        unsafe { OPEN = core::ptr::null_mut() };
    }

    /// Sends the next ping. An unanswered one counts as offline, unless `busy` says that data is
    /// still coming in: some networks block pings.
    pub fn send(&mut self, busy: bool) {
        if self.sent > 0.0 && clock() - self.sent < PATIENCE {
            return;
        }
        if self.sent > 0.0 {
            self.online = Some(busy);
            self.latency = None;
            history::add_check(if busy { history::ONLINE } else { history::OFFLINE });
        }
        self.sequence = self.sequence.wrapping_add(1);
        self.sent = clock();
        let p = packet(self.sequence);
        let mut to = [0u8; 16]; // sockaddr_in
        (to[0], to[1]) = (16, 2);
        to[4..8].copy_from_slice(&ADDRESS);
        unsafe { sendto(self.fd, p.as_ptr().cast(), p.len(), 0, to.as_ptr().cast(), 16) };
    }

    fn answered(&mut self) {
        let ms = (clock() - self.sent) * 1000.0;
        self.sent = 0.0;
        if let Some(before) = self.latency {
            // Moves a sixteenth of the way to each new difference, as in RTP and in Stats.
            let d = (ms - before).max(before - ms);
            self.jitter = Some(self.jitter.map_or(d, |j| j + (d - j) / 16.0));
        }
        self.latency = Some(ms);
        self.online = Some(true);
        history::add_check(history::ONLINE);
    }
}

extern "C" fn received(_: *mut c_void) {
    unsafe {
        if OPEN.is_null() {
            return;
        }
        let ping = &mut *OPEN;
        let mut data = [0u8; 256];
        let n = read(ping.fd, data.as_mut_ptr().cast(), data.len());
        if n > 0 && ping.sent > 0.0 && reply(&data[..n as usize]) == Some(ping.sequence) {
            ping.answered();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn packets_have_a_valid_checksum() {
        assert_eq!(checksum(&packet(7)), 0);
    }
    #[test]
    fn only_our_replies_count() {
        let mut data = vec![0x45];
        data.resize(20, 0);
        data.extend(packet(513));
        assert_eq!(reply(&data), None); // that is the request itself
        data[20] = 0;
        assert_eq!(reply(&data), Some(513));
        data[30] = 0;
        assert_eq!(reply(&data), None);
        assert_eq!(reply(&data[..25]), None);
    }
}
