//! Stands in for `sampler.m` where AppKit is missing, so the shared code and its
//! tests build on Linux. The desktop overlay only works on macOS.
use crate::Pick;

const AWAY: f32 = -10_000.;

pub unsafe fn huey_begin() {}

/// A pointer that never comes near Huey.
pub unsafe fn huey_pointer(w: *mut f32, h: *mut f32) -> Pick {
    unsafe {
        *w = crate::SIZE.0;
        *h = crate::SIZE.1;
    }
    Pick {
        x: AWAY,
        y: AWAY,
        rgb: -2,
    }
}

/// Every pick comes back cancelled.
pub unsafe fn huey_cursor(width: *mut f32) -> Pick {
    unsafe { *width = crate::SIZE.0 };
    Pick {
        x: AWAY,
        y: AWAY,
        rgb: -1,
    }
}

pub unsafe fn huey_menu(_shortcut: bool, _icon: *const u8, _len: usize) {}
