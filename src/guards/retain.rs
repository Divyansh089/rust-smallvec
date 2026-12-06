use {
    super::super::SmallVec,
    core::{
        alloc::Allocator,
        ptr::copy
    }
};

// Vec: [Kept, Kept, Hole, Hole, Hole, Hole, Unchecked, Unchecked]
//      |            ^- write                ^- read             |
//      |<-              original_len                          ->|
// Kept: Elements which predicate returns true on.
// Hole: Moved or dropped element slot.
// Unchecked: Unchecked valid elements.
//
// This drop guard will be invoked when predicate or `drop` of element
// panicked. It shifts unchecked elements to cover holes and
// `set_len` to the correct length. In cases when predicate and
// `drop` never panic, it will be optimized out.
pub struct RetainGuard<'valid, Item, const INLINE: usize, Heap: Allocator> {
    pub v: &'valid mut SmallVec<Item, INLINE, Heap>,
    pub read: usize,
    pub write: usize,
    pub original_len: usize
}

impl<Item, const INLINE: usize, Heap: Allocator> Drop for RetainGuard<'_, Item, INLINE, Heap> {
    #[cold]
    #[inline]
    fn drop(&mut self) {
        let remaining = self.original_len - self.read;
        // SAFETY: Trailing unchecked items must be valid since we never
        // touch them.
        unsafe {
            let pointer = self.v.as_mut_ptr();
            copy(pointer.add(self.read), pointer.add(self.write), remaining);
        }
        // SAFETY: After filling holes, all items are in contiguous
        // memory.
        unsafe {
            self.v.set_len(self.write + remaining);
        }
    }
}
