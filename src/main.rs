//! Rstats: a CPU, GPU, RAM, network and battery monitor in dependency-free Rust.
//!
//! One binary, three roles. The menu bar process (`bar`) samples totals and owns the icon.
//! Clicking it starts this binary again as the window (`panel`) or the right-click menu, which
//! exits on closing so that macOS takes back every byte. docs/02-architecture.md has the design.
#![cfg_attr(not(test), no_std, no_main)]
#![cfg_attr(test, allow(dead_code, unused_imports))]
// `msg!` and `fmt!` wrap foreign calls on purpose, so that callers stay readable.
#![allow(clippy::macro_metavars_in_unsafe)]

mod bar;
mod caffeine;
mod draw;
mod flow;
mod format;
mod history;
mod panel;
mod read;
mod slim;
mod sys;

use core::ffi::{c_char, c_int, CStr};
use sys::*;

#[cfg(not(test))]
#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    unsafe {
        #[cfg(debug_assertions)]
        if let Some(l) = _info.location() {
            let file = l.file();
            dprintf(2, c"panic at %.*s:%d\n".as_ptr(), file.len() as c_int, file.as_ptr(), l.line());
        }
        _exit(101)
    }
}

/// Usage: `Rstats`, or `Rstats --panel|--menu TAB X Y WIDTH HEIGHT` with the icon's position.
#[cfg_attr(not(test), no_mangle)]
extern "C" fn main(argc: c_int, argv: *const *const c_char) -> c_int {
    unsafe {
        let role = |name: &CStr| argc >= 7 && strcmp(*argv.add(1), name.as_ptr()) == 0;
        let (panel, menu) = (role(c"--panel"), role(c"--menu"));
        if !panel && !menu {
            slim::prepare();
        }

        let pool = objc_autoreleasePoolPush();
        let app = msg![cls(c"NSApplication"), c"sharedApplication"; Id];
        msg![app, c"setActivationPolicy:", 1 => isize; bool]; // accessory: no Dock icon
        if panel || menu {
            let f = |i| atof(*argv.add(i));
            let icon = rect(f(3), f(4), f(5), f(6));
            if menu {
                panel::run_menu(f(2) as u32, icon)
            } else {
                panel::run_window(app, f(2) as u32, icon)
            }
        } else {
            bar::run(app);
        }
        objc_autoreleasePoolPop(pool);
    }
    0
}
