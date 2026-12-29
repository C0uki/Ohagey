//! State that belongs to one thread.
//!
//! TSF makes a text service on a thread of the application and calls it on that
//! thread only. The `windows` crate cannot know this, and asks every COM object
//! to be `Send + Sync`. Rather than promise that and hope, this checks.

use std::mem::ManuallyDrop;
use std::thread::{self, ThreadId};

use windows::Win32::Foundation::RPC_E_WRONG_THREAD;
use windows::core::Result;

pub struct Apartment<T> {
    thread: ThreadId,
    value: ManuallyDrop<T>,
}

// SAFETY: the value is reached, and dropped, only on the thread that made it.
unsafe impl<T> Send for Apartment<T> {}
// SAFETY: as above.
unsafe impl<T> Sync for Apartment<T> {}

impl<T> Apartment<T> {
    pub fn new(value: T) -> Self {
        Self { thread: thread::current().id(), value: ManuallyDrop::new(value) }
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
            // SAFETY: dropped here and nowhere else.
            unsafe { ManuallyDrop::drop(&mut self.value) };
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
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
