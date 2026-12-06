use {
    super::super::iterators::drain::Drain,
    core::{
        alloc::Allocator,
        ptr::copy
    }
};

pub struct DrainGuard<'guard, 'valid, Item, const INLINE: usize, Heap: Allocator>(
    pub &'guard mut Drain<'valid, Item, INLINE, Heap>
);

impl<Item, const INLINE: usize, Heap: Allocator> Drop for DrainGuard<'_, '_, Item, INLINE, Heap> {
    #[inline]
    fn drop(&mut self) {
        if self.0.tail_len > 0 {
            unsafe {
                let source_vec = self.0.vec.as_mut();
                // memmove back untouched tail, update to new length
                let start = source_vec.len();
                let tail = self.0.tail_start;
                if tail != start {
                    let pointer = source_vec.as_mut_ptr();
                    let source = pointer.add(tail);
                    let destination = pointer.add(start);
                    copy(source, destination, self.0.tail_len);
                }
                source_vec.length.add(self.0.tail_len);
            }
        }
    }
}
