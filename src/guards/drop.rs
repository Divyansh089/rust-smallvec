use core::ptr::slice_from_raw_parts_mut;

pub struct DropGuard<Item> {
    pub pointer: *mut Item,
    pub length: usize
}

impl<Item> Drop for DropGuard<Item> {
    #[inline]
    fn drop(&mut self) {
        unsafe {
            slice_from_raw_parts_mut(self.pointer, self.length).drop_in_place();
        }
    }
}
