//! State that belongs to one thread.
//!
//! TSF makes a text service on a thread of the application and calls it on that
//! thread only. The `windows` crate cannot know this, and asks every COM object
//! to be `Send + Sync`. Rather than promise that and hope, this checks.

use std::cell::Cell;
use std::mem::ManuallyDrop;
use std::thread::{self, ThreadId};

use windows::Win32::Foundation::RPC_E_WRONG_THREAD;
use windows::core::Result;

use crate::guard::guard;
use crate::module::Alive;

/// What a COM object of ours holds. Keeps the DLL loaded as well.
pub struct Apartment<T> {
    thread: ThreadId,
    value: ManuallyDrop<T>,
    _alive: Alive,
}

// SAFETY: the value is reached, and dropped, only on the thread that made it.
unsafe impl<T> Send for Apartment<T> {}
// SAFETY: as above.
unsafe impl<T> Sync for Apartment<T> {}

impl<T> Apartment<T> {
    pub fn new(value: T) -> Self {
        Self { thread: thread::current().id(), value: ManuallyDrop::new(value), _alive: Alive::new() }
    }

    /// The value, or `RPC_E_WRONG_THREAD` anywhere but where it was made.
    pub fn get(&self) -> Result<&T> {
        if thread::current().id() == self.thread { Ok(&self.value) } else { Err(RPC_E_WRONG_THREAD.into()) }
    }
}

impl<T> Drop for Apartment<T> {
    fn drop(&mut self) {
        // Released last by another thread: leaking is the only safe choice.
        if thread::current().id() == self.thread {
            // `Release` is the one way in from Windows that is not ours to
            // write, so this is where it is guarded.
            // SAFETY: dropped here and nowhere else.
            guard((), || unsafe { ManuallyDrop::drop(&mut self.value) });
        }
    }
}

/// A value to copy out of. Nothing stays borrowed, so neither a call back from
/// Windows nor a fault can find it locked.
pub struct Slot<T>(Cell<Option<T>>);

impl<T> Default for Slot<T> {
    fn default() -> Self {
        Self(Cell::new(None))
    }
}

impl<T: Clone> Slot<T> {
    pub fn get(&self) -> Option<T> {
        let value = self.0.take();
        self.0.set(value.clone());
        value
    }

    pub fn set(&self, value: Option<T>) {
        self.0.set(value);
    }

    pub fn take(&self) -> Option<T> {
        self.0.take()
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;

    #[test]
    fn only_the_thread_that_made_it_reaches_it() {
        let value = Rc::new(Cell::new(1));
        let apartment = Apartment::new(value.clone());
        apartment.get().expect("the same thread").set(2);
        assert_eq!(value.get(), 2);

        let error = thread::scope(|scope| {
            scope.spawn(|| apartment.get().map(|_| ()).expect_err("another thread").code()).join().unwrap()
        });
        assert_eq!(error, RPC_E_WRONG_THREAD);

        drop(apartment);
        assert_eq!(Rc::strong_count(&value), 1, "dropped where it was made");

        let apartment = Apartment::new(value.clone());
        thread::spawn(move || drop(apartment)).join().unwrap();
        assert_eq!(Rc::strong_count(&value), 2, "not touched anywhere else");
    }
}
