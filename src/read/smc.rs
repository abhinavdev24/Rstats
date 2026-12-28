//! The SMC, the Mac's hardware controller. Only read commands are ever sent.

use super::cf::Entry;
use crate::sys::*;

// Byte offsets of the fields we use in the kernel driver's 80-byte parameter struct.
const SIZE: usize = 28;
const RESULT: usize = 40;
const COMMAND: usize = 42;
const VALUE: usize = 48;

// Values for the command field.
const READ_KEY_INFO: u8 = 9;
const READ_BYTES: u8 = 5;

/// The driver's single entry point; the command field picks the operation.
const HANDLE_EVENT: u32 = 2;

/// The driver's 80-byte parameter struct, accessed by offset.
#[repr(C, align(4))]
struct Param([u8; 80]);

/// A connection to the SMC, closed on drop.
pub struct Smc(u32);
impl Drop for Smc {
    fn drop(&mut self) {
        unsafe { IOServiceClose(self.0) };
    }
}

impl Smc {
    pub fn open() -> Option<Smc> {
        let service = Entry::service(c"AppleSMC")?;
        let mut c = 0;
        let r = unsafe { IOServiceOpen(service.0, mach_task_self_, 0, &mut c) };
        (r == 0).then_some(Smc(c))
    }

    fn call(&self, key: &[u8; 4], size: u32, command: u8) -> Option<Param> {
        let mut p = Param([0; 80]);
        p.0[0..4].copy_from_slice(&u32::from_be_bytes(*key).to_le_bytes());
        p.0[SIZE..SIZE + 4].copy_from_slice(&size.to_le_bytes());
        p.0[COMMAND] = command;
        let mut out = Param([0; 80]);
        let mut n = 80usize;
        let (i, o) = (p.0.as_ptr().cast(), out.0.as_mut_ptr().cast());
        let r = unsafe { IOConnectCallStructMethod(self.0, HANDLE_EVENT, i, 80, o, &mut n) };
        (r == 0 && out.0[RESULT] == 0).then_some(out)
    }

    /// The size of a sensor's value, or None if this Mac does not have the sensor.
    pub fn size(&self, key: &[u8; 4]) -> Option<u32> {
        let info = self.call(key, 0, READ_KEY_INFO)?.0;
        Some(u32::from_le_bytes([info[SIZE], info[SIZE + 1], info[SIZE + 2], info[SIZE + 3]]))
    }

    /// Reads a sensor. Two-byte values are 8.8 fixed point, four-byte values are floats.
    pub fn read(&self, key: &[u8; 4], size: u32) -> Option<f64> {
        let v = self.call(key, size, READ_BYTES)?.0;
        match size {
            2 => Some(i16::from_be_bytes([v[VALUE], v[VALUE + 1]]) as f64 / 256.0),
            4 => Some(f32::from_le_bytes([v[VALUE], v[VALUE + 1], v[VALUE + 2], v[VALUE + 3]]) as f64),
            _ => None,
        }
    }
}
