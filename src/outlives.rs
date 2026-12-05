#[cfg(feature = "std")]
use std::alloc::System;
use {
    alloc::alloc::Global,
    core::alloc::Allocator
};

/// # Safety
///
/// The allocated pointers must be valid for 'valid
pub unsafe trait Outlives<'valid> {}

unsafe impl Outlives<'static> for Global {}

#[cfg(feature = "std")]
unsafe impl Outlives<'static> for System {}

unsafe impl<'valid, Heap: Allocator> Outlives<'valid> for &'valid Heap {}
unsafe impl<'valid, Heap: Allocator> Outlives<'valid> for &'valid mut Heap {}
