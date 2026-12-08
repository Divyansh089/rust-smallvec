use {
    super::SmallVec,
    alloc::alloc::Global,
    zerocopy::{
        FromZeros,
        Immutable,
        Maybe,
        TryFromBytes,
        invariant::Alignment
    }
};

#[cfg_attr(docsrs, doc(cfg(feature = "zerocopy")))]
unsafe impl<Item, const INLINE: usize> TryFromBytes for SmallVec<Item, INLINE, Global> {
    #[inline(always)]
    fn only_derive_is_allowed_to_implement_this_trait() {}

    #[inline(always)]
    fn is_safe<Align>(_candidate: Maybe<'_, Self, Align>) -> bool
    where Align: Alignment {
        // Disallow arbitrary byte reads; only `FromZeros::new_zeroed()` is
        // supported.
        false
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "zerocopy")))]
unsafe impl<Item, const INLINE: usize> FromZeros for SmallVec<Item, INLINE, Global> {
    #[inline(always)]
    fn only_derive_is_allowed_to_implement_this_trait() {}

    #[inline]
    fn zero(&mut self) {
        // Replacing with an empty inline vec runs `Drop` on the old value,
        // which drops every item and frees the heap buffer if it had spilled.
        *self = Self::new();
        // SAFETY: all-zero bit pattern is valid empty inline state and old
        // value is already dropped, so overwriting it without a destructor is
        // fine. This also zeroes inline buffer, which `Self::new()` leaves
        // uninit.
        unsafe { core::ptr::write_bytes(&mut self.raw.inline, 0, 1) };
    }
}

// Items may be stored inline, so `Item` must be `Immutable` too.
#[cfg_attr(docsrs, doc(cfg(feature = "zerocopy")))]
unsafe impl<Item: Immutable, const INLINE: usize> Immutable for SmallVec<Item, INLINE, Global> {
    #[inline(always)]
    fn only_derive_is_allowed_to_implement_this_trait() {}
}
