//! Helpers shared by the integration tests.
//!
//! A test crate opts in with `mod common;`. Keep this file small: it holds
//! exactly one drop tracker and one counting/failing allocator, so that the
//! test files do not have to re-implement them.
#![allow(dead_code)]

use std::{
    alloc::{
        AllocError,
        Allocator,
        Global,
        Layout
    },
    cell::{
        Cell,
        RefCell
    },
    collections::HashMap,
    ptr::NonNull,
    rc::Rc,
    thread::panicking
};

/// Items produced by `Tracked::clone` get `id + CLONE_OFFSET`, so the drop log
/// tells originals and clones apart.
pub const CLONE_OFFSET: usize = 1000;

#[derive(Debug, Default)]
struct LogState {
    drops: RefCell<Vec<usize>>,
    clone_countdown: Cell<Option<usize>>,
    clones: Cell<usize>
}

/// Records the id of every `Tracked` that is dropped, in drop order.
///
/// A leak shows up as a missing id, a double drop as a repeated one.
#[derive(Debug, Clone, Default)]
pub struct DropLog(Rc<LogState>);

impl DropLog {
    pub fn new() -> Self { Self::default() }

    pub fn item(&self, id: usize) -> Tracked {
        Tracked {
            id,
            panic_on_drop: false,
            log: self.clone()
        }
    }

    /// An item whose `Drop` logs itself and then panics (unless the thread is
    /// already unwinding).
    pub fn panicking_item(&self, id: usize) -> Tracked {
        Tracked {
            id,
            panic_on_drop: true,
            log: self.clone()
        }
    }

    pub fn items(&self, ids: impl IntoIterator<Item = usize>) -> Vec<Tracked> {
        ids.into_iter().map(|id| self.item(id)).collect()
    }

    /// Drop order so far.
    pub fn drops(&self) -> Vec<usize> { self.0.drops.borrow().clone() }

    pub fn sorted_drops(&self) -> Vec<usize> {
        let mut drops = self.drops();
        drops.sort_unstable();
        drops
    }

    pub fn count(&self) -> usize { self.0.drops.borrow().len() }

    pub fn clear(&self) { self.0.drops.borrow_mut().clear(); }

    /// Makes the `nth` (0-based) `Tracked::clone` from now on panic.
    pub fn panic_on_clone(&self, nth: usize) { self.0.clone_countdown.set(Some(nth)); }

    /// Number of `Tracked::clone` calls, including the one that panicked.
    pub fn clones(&self) -> usize { self.0.clones.get() }

    /// Asserts that exactly the given ids were dropped, each exactly once, in
    /// any order.
    #[track_caller]
    pub fn assert_dropped_once(&self, ids: impl IntoIterator<Item = usize>) {
        let mut expected: Vec<usize> = ids.into_iter().collect();
        expected.sort_unstable();
        assert_eq!(self.sorted_drops(), expected, "drop log (sorted)");
    }
}

#[derive(Debug)]
pub struct Tracked {
    pub id: usize,
    pub panic_on_drop: bool,
    log: DropLog
}

impl Clone for Tracked {
    fn clone(&self) -> Self {
        let state = &self.log.0;
        state.clones.set(state.clones.get() + 1);
        if let Some(left) = state.clone_countdown.get() {
            if left == 0 {
                // Only the chosen clone panics; later ones (cleanup) succeed.
                state.clone_countdown.set(None);
                panic!("tracked clone panic");
            }
            state.clone_countdown.set(Some(left - 1));
        }
        Tracked {
            id: self.id + CLONE_OFFSET,
            panic_on_drop: false,
            log: self.log.clone()
        }
    }
}

impl Drop for Tracked {
    fn drop(&mut self) {
        self.log.0.drops.borrow_mut().push(self.id);
        if self.panic_on_drop && !panicking() {
            panic!("tracked drop panic");
        }
    }
}

#[derive(Debug, Default)]
pub struct AllocState {
    /// Address of every live block and the layout it was allocated with.
    pub live: HashMap<usize, Layout>,
    pub allocations: usize,
    pub deallocations: usize,
    pub grows: usize,
    pub shrinks: usize,
    /// Every allocate, grow and shrink call, failed or not.
    pub calls: usize,
    /// Number of times the allocator itself was cloned / dropped.
    pub clones: usize,
    pub drops: usize,
    /// `Some(n)`: let `n` more calls succeed, then fail one.
    pub fail_in: Option<usize>,
    pub fail_all: bool,
    /// Layout disagreements and frees of unknown pointers, in order.
    pub mismatches: Vec<String>
}

/// A [`Global`] wrapper that counts calls, remembers the layout of every live
/// block, and can be told to fail. Clones share one [`AllocState`].
///
/// It never panics, so a layout mismatch inside a `Drop` cannot abort the
/// test; tests assert that [`Counting::mismatches`] is empty instead.
#[derive(Debug, Default)]
pub struct Counting(pub Rc<RefCell<AllocState>>);

impl Clone for Counting {
    fn clone(&self) -> Self {
        self.0.borrow_mut().clones += 1;
        Counting(self.0.clone())
    }
}

impl Drop for Counting {
    fn drop(&mut self) { self.0.borrow_mut().drops += 1; }
}

impl Counting {
    pub fn new() -> Self { Self::default() }

    /// Makes the next allocate/grow/shrink call fail.
    pub fn fail_next(&self) { self.fail_after(0); }

    /// Lets `successes` calls succeed, then fails the one after.
    pub fn fail_after(&self, successes: usize) { self.0.borrow_mut().fail_in = Some(successes); }

    pub fn set_fail_all(&self, on: bool) { self.0.borrow_mut().fail_all = on; }

    pub fn live(&self) -> usize { self.0.borrow().live.len() }

    pub fn live_layouts(&self) -> Vec<Layout> { self.0.borrow().live.values().copied().collect() }

    pub fn calls(&self) -> usize { self.0.borrow().calls }

    /// `(allocations, grows, shrinks, deallocations)`
    pub fn counts(&self) -> (usize, usize, usize, usize) {
        let state = self.0.borrow();
        (
            state.allocations,
            state.grows,
            state.shrinks,
            state.deallocations
        )
    }

    pub fn mismatches(&self) -> Vec<String> { self.0.borrow().mismatches.clone() }

    /// Nothing live and no layout mismatch.
    #[track_caller]
    pub fn assert_balanced(&self) {
        assert_eq!(self.mismatches(), Vec::<String>::new(), "layout mismatches");
        assert_eq!(self.live(), 0, "leaked blocks: {:?}", self.live_layouts());
    }

    fn should_fail(&self) -> bool {
        let mut state = self.0.borrow_mut();
        state.calls += 1;
        if state.fail_all {
            return true;
        }
        match state.fail_in {
            Some(0) => {
                state.fail_in = None;
                true
            }
            Some(left) => {
                state.fail_in = Some(left - 1);
                false
            }
            None => false
        }
    }

    /// Returns the layout recorded for `ptr`, noting a mismatch if `given`
    /// differs. `None` if `ptr` is not a live block of this allocator.
    fn recorded(&self, op: &str, ptr: NonNull<u8>, given: Layout) -> Option<Layout> {
        let mut state = self.0.borrow_mut();
        match state.live.get(&ptr.as_ptr().addr()).copied() {
            Some(layout) => {
                if layout != given {
                    state
                        .mismatches
                        .push(format!("{op}: allocated with {layout:?}, called with {given:?}"));
                }
                Some(layout)
            }
            None => {
                state
                    .mismatches
                    .push(format!("{op}: unknown pointer {ptr:?} ({given:?})"));
                None
            }
        }
    }
}

// SAFETY: every operation forwards to `Global` with the layout that `Global`
// itself was given, and the bookkeeping never touches the blocks.
unsafe impl Allocator for Counting {
    fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
        if self.should_fail() {
            return Err(AllocError);
        }
        let block = Global.allocate(layout)?;
        let mut state = self.0.borrow_mut();
        state.allocations += 1;
        state
            .live
            .insert(block.cast::<u8>().as_ptr().addr(), layout);
        Ok(block)
    }

    unsafe fn deallocate(&self, ptr: NonNull<u8>, layout: Layout) {
        let Some(real) = self.recorded("deallocate", ptr, layout) else {
            // Do not hand an unknown pointer to `Global`.
            return;
        };
        {
            let mut state = self.0.borrow_mut();
            state.deallocations += 1;
            state.live.remove(&ptr.as_ptr().addr());
        }
        unsafe { Global.deallocate(ptr, real) }
    }

    unsafe fn grow(
        &self,
        ptr: NonNull<u8>,
        old_layout: Layout,
        new_layout: Layout
    ) -> Result<NonNull<[u8]>, AllocError> {
        if self.should_fail() {
            return Err(AllocError);
        }
        let real = self.recorded("grow", ptr, old_layout).ok_or(AllocError)?;
        let block = unsafe { Global.grow(ptr, real, new_layout)? };
        let mut state = self.0.borrow_mut();
        state.grows += 1;
        state.live.remove(&ptr.as_ptr().addr());
        state
            .live
            .insert(block.cast::<u8>().as_ptr().addr(), new_layout);
        Ok(block)
    }

    unsafe fn shrink(
        &self,
        ptr: NonNull<u8>,
        old_layout: Layout,
        new_layout: Layout
    ) -> Result<NonNull<[u8]>, AllocError> {
        if self.should_fail() {
            return Err(AllocError);
        }
        let real = self.recorded("shrink", ptr, old_layout).ok_or(AllocError)?;
        let block = unsafe { Global.shrink(ptr, real, new_layout)? };
        let mut state = self.0.borrow_mut();
        state.shrinks += 1;
        state.live.remove(&ptr.as_ptr().addr());
        state
            .live
            .insert(block.cast::<u8>().as_ptr().addr(), new_layout);
        Ok(block)
    }
}
