//! IOReport: the kernel's own counters, used for CPU frequency, Neural Engine power and FPS.

use super::cf::{cfstr, items, value, Owned};
use crate::sys::*;
use core::ffi::CStr;
use core::ptr::null;

/// A subscription to one group of counters. Everything is released on drop.
pub struct Report {
    channels: Owned,
    subscription: Owned,
    before: Owned,
    key: Owned,
}

/// One counter's change.
pub struct Channel(Cf);
impl Channel {
    pub fn name(&self) -> Cf {
        unsafe { IOReportChannelGetChannelName(self.0) }
    }
    pub fn unit(&self) -> Cf {
        unsafe { IOReportChannelGetUnitLabel(self.0) }
    }
    pub fn value(&self) -> f64 {
        unsafe { IOReportSimpleGetIntegerValue(self.0, 0) as f64 }
    }
    /// For counters of time spent in states: whether each state is idle, and the time in it.
    pub fn states(&self) -> impl Iterator<Item = (bool, i64)> + '_ {
        (0..unsafe { IOReportStateGetCount(self.0) }).map(|i| unsafe {
            let mut name = super::cf::BLANK;
            super::cf::string(IOReportStateGetNameForIndex(self.0, i), &mut name);
            let idle = [c"IDLE", c"DOWN", c"OFF"].iter().any(|s| strcmp(name.as_ptr(), s.as_ptr()) == 0);
            (idle, IOReportStateGetResidency(self.0, i))
        })
    }
}

impl Report {
    pub fn open(group: &CStr, subgroup: Option<&CStr>) -> Option<Report> {
        unsafe {
            let (group, subgroup) = (cfstr(group), subgroup.map(cfstr));
            let sub = subgroup.as_ref().map_or(null(), |s| s.0);
            let found = Owned(IOReportCopyChannelsInGroup(group.0, sub, 0, 0, 0));
            let key = cfstr(c"IOReportChannels");
            if value(found.0, key.0).is_null() {
                return None;
            }
            let channels = Owned(CFDictionaryCreateMutableCopy(null(), 0, found.0));
            let mut chosen = null();
            let subscription =
                Owned(IOReportCreateSubscription(null(), channels.0, &mut chosen, 0, null()));
            drop(Owned(chosen));
            if subscription.0.is_null() {
                return None;
            }
            let before = Owned(IOReportCreateSamples(subscription.0, channels.0, null()));
            Some(Report { channels, subscription, before, key })
        }
    }

    /// Calls `f` for every counter with its change since the last call.
    pub fn each_change(&mut self, mut f: impl FnMut(Channel)) {
        unsafe {
            let now = Owned(IOReportCreateSamples(self.subscription.0, self.channels.0, null()));
            if now.0.is_null() {
                return;
            }
            if !self.before.0.is_null() {
                let change = Owned(IOReportCreateSamplesDelta(self.before.0, now.0, null()));
                items(value(change.0, self.key.0)).for_each(|c| f(Channel(c)));
            }
            self.before = now;
        }
    }
}
