//! Network tab.

use super::charts::Chart;
use super::page::*;
use super::processes::{list, set_list, Icons, PROCESSES};
use super::tab::{Tab, NETWORK};
use crate::draw::{weight, Align, Tone};
use crate::format::{speed, traffic};
use crate::history::{self, clock, CHECKS, SAMPLES};
use crate::read::cf::{Text, BLANK};
use crate::read::net::{Details, Public, LOOKUPS};
use crate::read::ping::Ping;
use crate::read::procs::Connections;
use crate::read::tool;
use crate::{fmt, sys::*};
use core::ffi::CStr;

const CHART: f64 = 88.0;
const GRID: f64 = 30.0;
/// Seconds before the public address is asked for again.
const LOOKUP_INTERVAL: f64 = 600.0;
/// Seconds between checks of the interface.
const DETAILS_INTERVAL: f64 = 10.0;
/// The tool slot of the first lookup.
const LOOKUP_SLOT: usize = 1;

pub struct Net {
    ping: Ping,
    details: Option<Details>,
    details_at: f64,
    connections: Connections,
    up: Chart,
    down: Chart,
    pub icons: Icons,
}

/// The public addresses, kept while the window is open so that they are not asked for each time.
struct Known {
    addresses: [Public; 2],
    at: f64,
}
static mut KNOWN: Known = Known { addresses: [Public::NONE; 2], at: 0.0 };
fn known() -> &'static mut Known {
    unsafe { &mut *core::ptr::addr_of_mut!(KNOWN) }
}

impl Net {
    pub fn open() -> Net {
        Net {
            ping: Ping::CLOSED,
            details: None,
            details_at: 0.0,
            connections: Connections::NEW,
            up: Chart::new(Color::Red, false),
            down: Chart::new(Color::Blue, true),
            icons: Icons::new(),
        }
    }
    /// Called once the tab is where it will stay, because replies are written into it.
    pub fn start(&mut self) {
        self.ping.open();
    }

    pub fn read(&mut self) {
        if clock() - self.details_at > DETAILS_INTERVAL {
            self.details_at = clock();
            self.details = Details::read();
        }
        self.ping.send(super::ui().record.now.down > 2000.0);
        self.connections.start();
        let command = [
            c"/usr/bin/nettop",
            c"-P",
            c"-L",
            c"1",
            c"-n",
            c"-k",
            c"time,interface,state,rx_dupe,rx_ooo,re-tx,rtt_avg,rcvsize,tx_win,tc_class,tc_mgt,cc_algo,P,C,R,W,arch",
        ];
        tool::start(0, &command, connection_line, |_| connections_end());
        if known().at == 0.0 || clock() - known().at > LOOKUP_INTERVAL {
            self.look_up();
        }
    }

    pub fn look_up(&mut self) {
        known().at = clock();
        for (i, (url, version)) in LOOKUPS.iter().zip([c"-4", c"-6"]).enumerate() {
            let command = [c"/usr/bin/curl", c"-q", c"-s", version, c"-m", c"5", c"--proto", c"=https", url];
            tool::start(LOOKUP_SLOT + i, &command, address_line, |_| super::redraw());
        }
    }

    fn has_ipv6(&self) -> bool {
        known().addresses[1].ip[0] != 0
    }
    pub fn height(&self) -> f64 {
        let addresses = if self.has_ipv6() { 3.0 } else { 2.0 };
        DASHBOARD
            + SEPARATOR
            + CHART
            + SEPARATOR
            + GRID
            + 3.0 * SEPARATOR
            + (2.0 + 3.0 + addresses) * ROW
            + if is_long(&known().addresses[1]) { SECOND_LINE } else { 0.0 }
            + PROCESSES
    }

    pub fn draw(&mut self, p: &mut Page) {
        let now = &p.record.now;
        for (i, (v, arrow, name, color)) in
            [(now.up, c"↑", c"Upload", Color::Red), (now.down, c"↓", c"Download", Color::Blue)]
                .into_iter()
                .enumerate()
        {
            let y = p.y + 34.0 + i as f64 * 48.0;
            p.canvas.fill(rect(24.0, y - 14.0, 28.0, 28.0), 5.0, Tone::Box.ink());
            p.colored(arrow.as_ptr(), 32.0, y, 17.0, weight::MEDIUM, color);
            let (number, unit) = speed(v);
            let x = p.colored(number.p(), 62.0, y - 7.0, 19.0, weight::BOLD, color);
            p.colored(unit.as_ptr(), x + 4.0, y - 5.0, 11.5, weight::SEMIBOLD, color);
            p.text(name.as_ptr(), 62.0, y + 11.0, 10.0, weight::REGULAR, Tone::Dim, Align::Left);
        }
        let ms = |v: Option<f64>| v.map_or(fmt!(c"–"), |v| fmt!(c"%.1f ms", v));
        let online = match self.ping.online {
            None => fmt!(c"Checking…"),
            Some(true) => fmt!(c"Online"),
            Some(false) => fmt!(c"Offline"),
        };
        p.facts([
            (&online, c"Internet connection"),
            (&ms(self.ping.latency), c"Latency"),
            (&ms(self.ping.jitter), c"Jitter"),
        ]);
        p.y += DASHBOARD;

        self.chart(p);
        self.grid(p);

        p.separator(c"Details", Some(Action::ResetTotals));
        p.row(c"Total upload:", &traffic(now.total_up), Some(Color::Red));
        p.row(c"Total download:", &traffic(now.total_down), Some(Color::Blue));

        let none = BLANK;
        let (title, up, mut mac, mut ip) =
            self.details.map_or((none, false, none, none), |d| (d.title, d.up, d.mac, d.ip));
        let mut public = known().addresses;
        super::debug::hide_addresses(&mut mac, &mut ip, &mut public);
        p.separator(c"Interface", None);
        text_row(p, c"Interface:", &title);
        p.row(c"Status:", &if up { fmt!(c"Up") } else { fmt!(c"Down") }, None);
        text_row(p, c"Physical address:", &mac);

        p.separator(c"Address", Some(Action::RefreshAddress));
        text_row(p, c"Local IP:", &ip);
        let [v4, v6] = &public;
        address_row(p, v4);
        if self.has_ipv6() {
            address_row(p, v6);
        }

        let show = |v: f64| {
            let (n, unit) = speed(v);
            fmt!(c"%s %s", n.p(), unit.as_ptr())
        };
        p.processes(list(NETWORK), &mut self.icons, c"", show, true);
    }

    /// Upload above the line, download below it, each scaled to its own highest value.
    fn chart(&self, p: &mut Page) {
        p.separator(c"Usage history", None);
        let half = CHART / 2.0;
        let highest = |f: fn(&history::Sample) -> u32| {
            (0..SAMPLES).map(|i| f(&p.record.sample(i))).max().unwrap_or(0).max(1000) as f64
        };
        let (up, down) = (highest(|s| s.up), highest(|s| s.down));
        self.up.draw(p, p.y, half, |s| s.up as f64 / up);
        self.down.draw(p, p.y + half, half, |s| s.down as f64 / down);
        for (v, y) in [(up, p.y + 7.0), (down, p.y + CHART - 7.0)] {
            let (n, unit) = speed(v);
            let label = fmt!(c"%s %s", n.p(), unit.as_ptr());
            p.text(label.p(), 2.0, y, 10.0, weight::REGULAR, Tone::Dim, Align::Left);
        }
        p.y += CHART;
    }

    fn grid(&self, p: &mut Page) {
        const COLUMNS: usize = 30;
        const STEP: f64 = INNER / COLUMNS as f64;
        p.separator(c"Connectivity history", None);
        for i in 0..CHECKS {
            let (x, y) = ((i % COLUMNS) as f64 * STEP, (i / COLUMNS) as f64 * 10.0);
            let cell = rect(x + 0.9, p.y + y, STEP - 1.8, 8.0);
            match history::check(i) {
                history::ONLINE => p.fill(cell, 1.5, Color::Green),
                history::OFFLINE => p.fill(cell, 1.5, Color::Red),
                history::UNKNOWN => p.canvas.fill(cell, 1.5, Tone::Rest.ink()),
                _ => p.canvas.fill(cell, 1.5, Tone::Faint.ink()),
            }
        }
        p.y += GRID;
    }
}
impl Drop for Net {
    fn drop(&mut self) {
        self.ping.close();
    }
}

fn text_row(p: &mut Page, label: &CStr, value: &Text) {
    let value = if value[0] == 0 { c"–".as_ptr() } else { value.as_ptr() };
    p.any_row(label, value, 12.5, None, None);
}
/// Longest address that fits next to its label.
const LONGEST: usize = 26;
const SECOND_LINE: f64 = 16.0;
fn is_long(a: &Public) -> bool {
    a.ip[LONGEST] != 0
}
fn address_row(p: &mut Page, a: &Public) {
    let country = a.country.as_ptr();
    if a.ip[0] == 0 {
        text_row(p, c"Public IP:", &a.ip);
    } else if !is_long(a) {
        let text = fmt!(c"%s  %s", a.ip.as_ptr(), country);
        p.any_row(c"Public IP:", text.p(), 12.5, None, None);
    } else {
        // Break it after the last colon that fits.
        let fits = &a.ip[..LONGEST];
        let at = fits.iter().rposition(|c| *c as u8 == b':').map_or(LONGEST, |i| i + 1);
        p.any_row(c"Public IP:", fmt!(c"%.*s", at as i32, a.ip.as_ptr()).p(), 12.5, None, None);
        let rest = fmt!(c"%s  %s", a.ip[at..].as_ptr(), country);
        p.text(rest.p(), INNER - 3.0, p.y + 5.0, 12.5, weight::SEMIBOLD, Tone::Text, Align::Right);
        p.y += SECOND_LINE;
    }
}

fn connection_line(_: usize, line: &[u8]) {
    if let Tab::Net(t) = &mut super::ui().tab {
        t.connections.line(line);
    }
}
fn connections_end() {
    if let Tab::Net(t) = &mut super::ui().tab {
        if let Some(top) = t.connections.finish() {
            set_list(NETWORK, top);
            super::redraw();
        }
    }
}
fn address_line(slot: usize, line: &[u8]) {
    known().addresses[slot - LOOKUP_SLOT].line(line);
}
