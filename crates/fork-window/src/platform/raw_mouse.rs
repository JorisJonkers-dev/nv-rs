// SPDX-License-Identifier: GPL-3.0-only
//! macOS: the mouse's own motion, without the system's pointer acceleration.
//!
//! winit's `DeviceEvent::MouseMotion` on macOS is AppKit's `NSEvent.deltaX/deltaY`, which are the
//! pointer's movement after the system's acceleration curve (System Settings, Mouse, "Tracking
//! speed"): the same hand movement turns the view further the faster it is made, and a held pointer
//! (`CGAssociateMouseAndMouseCursorPosition(false)`) does not change that. DirectInput's exclusive
//! mouse on Windows hands the game the device's counts, so the game's look is linear in them.
//!
//! The GameController framework's `GCMouse` (macOS 11) hands over the device's own deltas, with no
//! acceleration, for programs in front. Each mouse's `mouseMovedHandler` is set here, for the mice
//! there are and for each that connects later, and each motion goes on to `sink`. Once one has
//! arrived ([`active`]) the caller leaves winit's accelerated motion out; until then (no
//! GameController mouse: a remote desktop, a virtual machine) winit's motion stands in.

use block2::RcBlock;
use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Once};

#[link(name = "GameController", kind = "framework")]
unsafe extern "C" {
    static GCMouseDidConnectNotification: *const AnyObject;
}

/// Set by the first motion `GCMouse` gave.
static ACTIVE: AtomicBool = AtomicBool::new(false);
static START: Once = Once::new();

/// Whether the device's own motion is arriving, so winit's accelerated motion is to be ignored.
pub(crate) fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

/// A `GCMouse` delta as window motion: its y grows upwards, the window's downwards.
pub(crate) fn window_motion(dx: f32, dy: f32) -> (f64, f64) {
    (f64::from(dx), -f64::from(dy))
}

/// Starts listening (once per process; later calls do nothing). Runs on the main thread, where
/// the handlers are called as well (`GCMouse.handlerQueue` is the main queue). `sink` gets each
/// motion in window pixels.
pub(crate) fn start(sink: Arc<dyn Fn(f64, f64) + Send + Sync>) {
    START.call_once(|| unsafe { listen(sink) });
}

/// # Safety
/// Calls into the Objective-C runtime with the signatures of the GameController framework's
/// `GCMouse`, `GCMouseInput` and Foundation's `NSNotificationCenter`.
unsafe fn listen(sink: Arc<dyn Fn(f64, f64) + Send + Sync>) {
    let Some(class) = AnyClass::get(c"GCMouse") else {
        eprintln!(
            "fork-window: no GameController mouse (macOS before 11): the system's motion is used"
        );
        return;
    };
    let on_mouse = {
        let sink = sink.clone();
        move |mouse: *mut AnyObject| unsafe { attach(mouse, &sink) }
    };
    let mice: Option<Retained<AnyObject>> = msg_send![class, mice];
    if let Some(mice) = mice {
        let count: usize = msg_send![&*mice, count];
        for i in 0..count {
            let mouse: *mut AnyObject = msg_send![&*mice, objectAtIndex: i];
            on_mouse(mouse);
        }
    }
    // Mice that connect later (and one that was not ready yet).
    let Some(centre) = AnyClass::get(c"NSNotificationCenter") else {
        return;
    };
    let connected = RcBlock::new(move |note: *mut AnyObject| {
        if note.is_null() {
            return;
        }
        let mouse: *mut AnyObject = unsafe { msg_send![note, object] };
        on_mouse(mouse);
    });
    let default: *mut AnyObject = msg_send![centre, defaultCenter];
    let _token: Option<Retained<AnyObject>> = msg_send![
        default,
        addObserverForName: GCMouseDidConnectNotification,
        object: ptr::null::<AnyObject>(),
        queue: ptr::null::<AnyObject>(),
        usingBlock: &*connected
    ];
    // The centre keeps the observer for the process's life; the block was copied into it.
}

/// Sets `mouse`'s motion handler to `sink`.
///
/// # Safety
/// `mouse` is null or a `GCMouse`.
unsafe fn attach(mouse: *mut AnyObject, sink: &Arc<dyn Fn(f64, f64) + Send + Sync>) {
    if mouse.is_null() {
        return;
    }
    let input: *mut AnyObject = msg_send![mouse, mouseInput];
    if input.is_null() {
        return;
    }
    let sink = sink.clone();
    let handler = RcBlock::new(move |_input: *mut AnyObject, dx: f32, dy: f32| {
        ACTIVE.store(true, Ordering::Relaxed);
        let (x, y) = window_motion(dx, dy);
        sink(x, y);
    });
    let _: () = msg_send![input, setMouseMovedHandler: &*handler];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn up_is_negative_in_the_window() {
        assert_eq!(window_motion(3.0, 2.0), (3.0, -2.0));
        assert_eq!(window_motion(-1.5, -4.0), (-1.5, 4.0));
    }

    #[test]
    fn nothing_is_active_before_the_first_motion() {
        assert!(!active());
    }
}
