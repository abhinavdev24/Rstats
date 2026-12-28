//! The five tabs, and what they share: loading, reading, drawing and unloading.
//!
//! A tab owns everything it needs. Dropping it stops its work and frees its memory.

use super::page::{Icons, Page};
use super::{tab_battery, tab_cpu, tab_gpu, tab_net, tab_ram};
use crate::read::procs::Top;
use core::ffi::CStr;
use core::ptr::addr_of_mut;

pub const COUNT: usize = 5;
pub const CPU: u32 = 0;
pub const GPU: u32 = 1;
pub const RAM: u32 = 2;
pub const NETWORK: u32 = 3;
pub const BATTERY: u32 = 4;
pub static NAMES: [&CStr; COUNT] = [c"CPU", c"GPU", c"RAM", c"Network", c"Battery"];

// Boxing the large ones would need an allocator, and there is only ever one tab.
#[allow(clippy::large_enum_variant)]
pub enum Tab {
    None,
    Cpu(tab_cpu::Cpu),
    Gpu(tab_gpu::Gpu),
    Ram(tab_ram::Ram),
    Net(tab_net::Net),
    Battery(tab_battery::Battery),
}

impl Tab {
    /// Loads a tab into `self`, which must be `None`: tabs may keep pointers to themselves.
    pub fn load(&mut self, which: u32) {
        *self = match which {
            CPU => Tab::Cpu(tab_cpu::Cpu::open()),
            GPU => Tab::Gpu(tab_gpu::Gpu::open()),
            RAM => Tab::Ram(tab_ram::Ram::open()),
            NETWORK => Tab::Net(tab_net::Net::open()),
            _ => Tab::Battery(tab_battery::Battery::open()),
        };
        if let Tab::Net(t) = self {
            t.start();
        }
    }
    /// Takes the next readings.
    pub fn read(&mut self) {
        match self {
            Tab::None => {}
            Tab::Cpu(t) => t.read(),
            Tab::Gpu(t) => t.read(),
            Tab::Ram(t) => t.read(),
            Tab::Net(t) => t.read(),
            Tab::Battery(t) => t.read(),
        }
    }
    pub fn height(&self) -> f64 {
        match self {
            Tab::None => 0.0,
            Tab::Cpu(t) => t.height(),
            Tab::Gpu(_) => tab_gpu::HEIGHT,
            Tab::Ram(_) => tab_ram::HEIGHT,
            Tab::Net(t) => t.height(),
            Tab::Battery(t) => t.height(),
        }
    }
    pub fn draw(&mut self, page: &mut Page) {
        match self {
            Tab::None => {}
            Tab::Cpu(t) => t.draw(page),
            Tab::Gpu(t) => t.draw(page),
            Tab::Ram(t) => t.draw(page),
            Tab::Net(t) => t.draw(page),
            Tab::Battery(t) => t.draw(page),
        }
    }
    /// The icons of the tab's process list.
    pub fn icons(&mut self) -> Option<&mut Icons> {
        match self {
            Tab::None => None,
            Tab::Cpu(t) => Some(&mut t.icons),
            Tab::Gpu(t) => Some(&mut t.icons),
            Tab::Ram(t) => Some(&mut t.icons),
            Tab::Net(t) => Some(&mut t.icons),
            Tab::Battery(t) => Some(&mut t.icons),
        }
    }
}

/// The last process list of each tab. This is the only thing kept after leaving one, so that
/// coming back does not start with an empty list.
static mut LISTS: [Top; COUNT] = [Top::EMPTY; COUNT];

pub fn list(tab: u32) -> &'static mut Top {
    unsafe { &mut (*addr_of_mut!(LISTS))[tab as usize] }
}

/// Replaces a tab's process list, looking up the names of new entries.
pub fn set_list(tab: u32, mut top: Top) {
    top.name_all(list(tab));
    *list(tab) = top;
}
