//! Keeps our faults out of the application we are loaded into (decision 0017).
//!
//! This DLL runs inside Notepad, Chrome, Word: everything the user types in.
//! Losing the IME is recoverable, losing an unsaved document is not. So every
//! way in from Windows goes through [`guard`], which stops both kinds of
//! failure: a panic, and a fault such as an access violation.
//!
//! A panic unwinds and drops what it passes. **A fault does not.** The frames
//! between it and the guard are simply abandoned, so whatever they had borrowed
//! stays borrowed. Nothing shared may be left in a state that later calls
//! cannot recover from.

use std::any::Any;
use std::ffi::{c_ulong, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Once;

use windows::Win32::Foundation::E_UNEXPECTED;
use windows::Win32::System::Diagnostics::Debug::OutputDebugStringW;
use windows::core::{HSTRING, Result};

use crate::log::log;

unsafe extern "C-unwind" {
    fn ohagey_guard(body: unsafe extern "C-unwind" fn(*mut c_void), context: *mut c_void) -> c_ulong;
}

type Caught<R> = std::result::Result<R, Box<dyn Any + Send>>;

/// Runs `body`, or gives `failed` if it does not come back.
pub fn guard<R>(failed: R, body: impl FnOnce() -> R) -> R {
    struct Call<F, R> {
        body: Option<F>,
        result: Option<Caught<R>>,
    }

    unsafe extern "C-unwind" fn run<F: FnOnce() -> R, R>(context: *mut c_void) {
        // SAFETY: `context` is the `Call` below, which outlives this.
        let call = unsafe { &mut *context.cast::<Call<F, R>>() };
        if let Some(body) = call.body.take() {
            call.result = Some(catch_unwind(AssertUnwindSafe(body)));
        }
    }

    fn call<F: FnOnce() -> R, R>(body: F) -> (c_ulong, Option<Caught<R>>) {
        let mut call = Call { body: Some(body), result: None };
        // SAFETY: `run` gets the type it expects, and only during the call.
        let fault = unsafe { ohagey_guard(run::<F, R>, (&raw mut call).cast()) };
        (fault, call.result)
    }

    quiet_panics();
    match call(body) {
        (0, Some(Ok(result))) => result,
        (0, Some(Err(payload))) => {
            // Dropping it could panic again, out here.
            std::mem::forget(payload);
            failed
        }
        (fault, _) => {
            report(&format!("fault 0x{fault:08X}"));
            failed
        }
    }
}

/// [`guard`] for a COM method. The caller learns that the call did not happen.
pub fn guarded<T>(body: impl FnOnce() -> Result<T>) -> Result<T> {
    guard(Err(E_UNEXPECTED.into()), body)
}

/// Says where a panic was, not what it said: the message may quote what the
/// user typed. The hook is ours alone, since the DLL has its own copy of std.
fn quiet_panics() {
    static ONCE: Once = Once::new();
    if cfg!(test) {
        // The test runner shows what a failed assertion said.
        return;
    }
    ONCE.call_once(|| {
        std::panic::set_hook(Box::new(|info| match info.location() {
            Some(at) => report(&format!("panic at {}:{}", at.file(), at.line())),
            None => report("panic"),
        }));
    });
}

/// To a debugger on this machine if there is one (decision 0016), and to the
/// log if it is on.
fn report(what: &str) {
    log!("{what}; the application was shielded");
    let line = HSTRING::from(format!("Ohagey: {what}; the application was shielded\n"));
    // SAFETY: `line` is a valid string for the length of the call.
    unsafe { OutputDebugStringW(&line) };
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::hint::black_box;

    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::TextServices::{ITfContext, ITfKeyEventSink, ITfKeyEventSink_Impl};
    use windows::core::{BOOL, GUID, Ref, implement};

    use super::*;
    use crate::apartment::Apartment;

    const NULL: usize = 1;
    const DIVIDE: usize = 2;
    const ILLEGAL: usize = 3;
    const PANIC: usize = 4;
    const DEEP: usize = 5;

    #[inline(never)]
    fn fail(how: usize) -> bool {
        // SAFETY: none; that is the point.
        unsafe {
            match how {
                // By hand, because a debug build of Rust notices a null pointer
                // itself and ends the process without unwinding.
                NULL => {
                    let read: u64;
                    std::arch::asm!("mov {0}, [{0}]", inout(reg) 0u64 => read);
                    read == 0
                }
                DIVIDE => {
                    std::arch::asm!("xor ecx, ecx", "mov eax, 1", "cdq", "idiv ecx",
                        out("eax") _, out("ecx") _, out("edx") _);
                    true
                }
                ILLEGAL => std::arch::asm!("ud2", options(noreturn)),
                PANIC => panic!("on purpose"),
                DEEP => {
                    // Frames with something to drop between the fault and the guard.
                    let owned: Vec<String> = (0..black_box(10)).map(|n| n.to_string()).collect();
                    let failed = owned.iter().any(|_| fail(NULL));
                    drop(owned);
                    failed
                }
                _ => true,
            }
        }
    }

    /// Fails inside the method, as an ordinary mistake would.
    #[implement(ITfKeyEventSink, Agile = false)]
    struct Sink {
        calls: Apartment<Cell<u32>>,
    }

    impl ITfKeyEventSink_Impl for Sink_Impl {
        fn OnSetFocus(&self, _foreground: BOOL) -> Result<()> {
            Ok(())
        }
        fn OnTestKeyDown(&self, _: Ref<ITfContext>, how: WPARAM, _: LPARAM) -> Result<BOOL> {
            guarded(|| {
                let calls = self.calls.get()?;
                calls.set(calls.get() + 1);
                Ok(fail(how.0).into())
            })
        }
        fn OnTestKeyUp(&self, _: Ref<ITfContext>, _: WPARAM, _: LPARAM) -> Result<BOOL> {
            Ok(false.into())
        }
        fn OnKeyDown(&self, _: Ref<ITfContext>, _: WPARAM, _: LPARAM) -> Result<BOOL> {
            Ok(false.into())
        }
        fn OnKeyUp(&self, _: Ref<ITfContext>, _: WPARAM, _: LPARAM) -> Result<BOOL> {
            Ok(false.into())
        }
        fn OnPreservedKey(&self, _: Ref<ITfContext>, _: *const GUID) -> Result<BOOL> {
            Ok(false.into())
        }
    }

    /// Called through the vtable, as Windows does.
    fn press(sink: &ITfKeyEventSink, how: usize) -> Result<BOOL> {
        // SAFETY: a live COM object, and a null context it does not use.
        unsafe { sink.OnTestKeyDown(None, WPARAM(how), LPARAM(0)) }
    }

    #[test]
    fn the_caller_survives_every_way_to_fail() {
        let sink: ITfKeyEventSink = Sink { calls: Apartment::new(Cell::new(0)) }.into();
        for round in 0..100 {
            for how in [NULL, DIVIDE, ILLEGAL, PANIC, DEEP] {
                let error = press(&sink, how).expect_err("it failed");
                assert_eq!(error.code(), E_UNEXPECTED, "way {how}, round {round}");
                assert!(press(&sink, 0).is_ok_and(|eaten| eaten.as_bool()), "and works after way {how}");
            }
        }
    }

    #[test]
    fn it_works_on_a_thread_of_the_application() {
        std::thread::spawn(|| {
            let sink: ITfKeyEventSink = Sink { calls: Apartment::new(Cell::new(0)) }.into();
            assert!(press(&sink, NULL).is_err());
            assert!(press(&sink, PANIC).is_err());
        })
        .join()
        .expect("the thread lives");
    }

    #[test]
    fn a_guard_inside_a_guard_stops_it_first() {
        let outer = guard("outer failed", || {
            assert_eq!(guard(7, || i32::from(fail(NULL))), 7);
            assert_eq!(guard(8, || i32::from(fail(PANIC))), 8);
            "outer fine"
        });
        assert_eq!(outer, "outer fine");
    }

    #[test]
    fn a_panic_cleans_up_and_a_fault_does_not() {
        for (how, still_borrowed) in [(PANIC, false), (NULL, true)] {
            let shared = RefCell::new(0);
            guard(false, || {
                let _borrow = shared.borrow_mut();
                fail(how)
            });
            assert_eq!(shared.try_borrow().is_err(), still_borrowed, "way {how}");
        }
    }

    #[test]
    fn a_debugger_and_a_stack_overflow_are_left_alone() {
        unsafe extern "C" {
            fn ohagey_guard_filter(code: c_ulong) -> i32;
        }
        // SAFETY: a pure function.
        let handled = |code| unsafe { ohagey_guard_filter(code) } != 0;
        assert!(handled(0xC000_0005), "access violation");
        assert!(handled(0xC000_0094), "integer division by zero");
        assert!(!handled(0x8000_0003), "breakpoint");
        assert!(!handled(0x8000_0004), "single step");
        assert!(!handled(0xC000_00FD), "stack overflow");
    }
}
