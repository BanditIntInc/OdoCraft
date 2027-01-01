//! Only in tests: a limit on memory. A test that runs wild ends with an error long before the computer runs out.
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// Most memory one test run may hold, in bytes. All tests together stay far below.
pub const MOST: usize = 4 << 30;

static HELD: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

pub struct Capped;

/// Books `n` bytes. False when that would be too much; then nothing is booked, not even for a moment,
/// since other tests that ask at the same time would be refused as well.
fn take(n: usize) -> bool {
    let Ok(was) = HELD.try_update(Relaxed, Relaxed, |h| h.checked_add(n).filter(|s| *s <= MOST)) else { return false };
    let now = was + n;
    if now > PEAK.load(Relaxed) {
        PEAK.fetch_max(now, Relaxed);
    }
    true
}
fn give(n: usize) {
    HELD.fetch_sub(n, Relaxed);
}
/// The most that was held at one time so far.
pub fn peak() -> usize {
    PEAK.load(Relaxed)
}

// Refusing with a null pointer is what an allocator does when memory is gone: the program then ends with a message.
unsafe impl GlobalAlloc for Capped {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if !take(l.size()) {
            return std::ptr::null_mut();
        }
        let p = unsafe { System.alloc(l) };
        if p.is_null() {
            give(l.size());
        }
        p
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        if !take(l.size()) {
            return std::ptr::null_mut();
        }
        let p = unsafe { System.alloc_zeroed(l) };
        if p.is_null() {
            give(l.size());
        }
        p
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        if !take(n) {
            return std::ptr::null_mut();
        }
        let q = unsafe { System.realloc(p, l, n) };
        give(if q.is_null() { n } else { l.size() });
        q
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) };
        give(l.size());
    }
}

#[test]
fn memory_has_a_limit() {
    // Refused before the system is even asked, so this needs no memory at all.
    let mut v: Vec<u8> = Vec::new();
    assert!(v.try_reserve_exact(MOST + 1).is_err());
    assert!(v.try_reserve_exact(1 << 20).is_ok());
    assert!(peak() >= 1 << 20 && peak() <= MOST);
}

#[test]
fn a_refused_request_leaves_others_alone() {
    std::thread::scope(|s| {
        let small = s.spawn(|| (0..200_000).all(|i| Vec::<u8>::new().try_reserve_exact(8 + i % 64).is_ok()));
        while !small.is_finished() {
            assert!(Vec::<u8>::new().try_reserve_exact(MOST + 1).is_err());
        }
        assert!(small.join().unwrap(), "a small request was refused because of a large one");
    });
}
