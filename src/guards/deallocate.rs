use core::{
    alloc::{
        Allocator,
        Layout
    },
    ptr::NonNull
};

pub struct DeallocateGuard<'valid, Heap: Allocator> {
    pub pointer: NonNull<u8>,
    pub size_bytes: usize,
    pub align: usize,
    pub allocator: &'valid Heap
}

impl<Heap: Allocator> Drop for DeallocateGuard<'_, Heap> {
    #[inline]
    fn drop(&mut self) {
        unsafe {
            if self.size_bytes > 0 {
                Allocator::deallocate(
                    self.allocator,
                    self.pointer,
                    Layout::from_size_align_unchecked(self.size_bytes, self.align)
                );
            }
        }
    }
}
