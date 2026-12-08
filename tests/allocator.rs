//! Allocator interaction and error paths (smallvec#939).
//!
//! Everything here runs against the counting/failing allocator from
//! `tests/common`. The infallible methods abort through `handle_alloc_error`
//! when the allocator fails, so only the `try_*` family is tested for that.
//! Zero-sized items live in the ZST tests.
mod common;

use {
    common::Counting,
    smallvec::{
        SmallVec,
        SmallVecError
    },
    std::{
        alloc::{
            Allocator,
            Layout
        },
        ptr::NonNull
    }
};

trait Make {
    fn make(index: usize) -> Self;
}

impl Make for u8 {
    fn make(index: usize) -> Self { index as u8 }
}

impl Make for u32 {
    fn make(index: usize) -> Self { index as u32 }
}

/// 64-byte aligned, 64 bytes big: the layout is rebuilt from
/// `capacity * size_of` and `align_of`, which is where it could silently go
/// wrong.
#[repr(align(64))]
#[derive(Debug, Clone, Copy)]
#[allow(dead_code, reason = "only its size and alignment matter")]
struct Big([u8; 24]);

impl Make for Big {
    fn make(index: usize) -> Self { Big([index as u8; 24]) }
}

// --------------------------------------------------------------- layouts

fn layouts_stay_consistent<Item: Make, const N: usize>() {
    let alloc = Counting::new();

    // spill, grow repeatedly, shrink, shrink to fit, grow again, drop
    let mut v: SmallVec<Item, N, Counting> = SmallVec::new_in(alloc.clone());
    for index in 0..40 {
        v.push(Item::make(index));
    }
    assert!(v.spilled());
    v.shrink_to(20);
    v.truncate(5);
    v.shrink_to_fit();
    v.reserve(100);
    drop(v);
    assert_eq!(alloc.live(), 0);

    // into Vec, spilled and inline
    for count in [3, 40] {
        let mut v: SmallVec<Item, N, Counting> = SmallVec::new_in(alloc.clone());
        v.extend((0..count).map(Item::make));
        let vec: Vec<Item, Counting> = v.into();
        assert_eq!(vec.len(), count);
        drop(vec);
    }

    // into Box<[T]>
    let mut v: SmallVec<Item, N, Counting> = SmallVec::new_in(alloc.clone());
    v.extend((0..40).map(Item::make));
    let boxed: Box<[Item], Counting> = v.into();
    drop(boxed);

    // partially consumed IntoIter
    let mut v: SmallVec<Item, N, Counting> = SmallVec::new_in(alloc.clone());
    v.extend((0..40).map(Item::make));
    let mut iterator = v.into_iter();
    iterator.next();
    iterator.next_back();
    drop(iterator);

    alloc.assert_balanced();
    let (_allocations, grows, shrinks, _deallocations) = alloc.counts();
    assert!(
        grows > 0 && shrinks > 0,
        "the scenario must exercise grow and shrink"
    );
}

#[test]
fn layouts_are_consistent() {
    layouts_stay_consistent::<u8, 2>();
    layouts_stay_consistent::<u8, 0>();
    layouts_stay_consistent::<u32, 3>();
    layouts_stay_consistent::<Big, 2>();
    layouts_stay_consistent::<Big, 0>();
}

#[test]
fn leak_into_a_borrowed_allocator() {
    let alloc = Counting::new();
    let mut v: SmallVec<Big, 0, &Counting> = SmallVec::with_capacity_in(5, &alloc);
    v.extend((0..5).map(Big::make));
    assert_eq!(v.capacity(), 5);

    let leaked: &mut [Big] = v.leak();
    assert_eq!(leaked.len(), 5);
    assert_eq!(alloc.live(), 1);

    // Free the leaked buffer through the allocator to stay Miri-clean.
    let pointer = NonNull::new(leaked.as_mut_ptr()).unwrap().cast::<u8>();
    // SAFETY: the block was allocated by `alloc` with exactly this layout and
    // `Big` has no destructor.
    unsafe { alloc.deallocate(pointer, Layout::array::<Big>(5).unwrap()) };
    alloc.assert_balanced();
}

// ------------------------------------------------------------- failures

fn assert_allocation_error<Value>(result: Result<Value, SmallVecError>) {
    match result {
        Err(SmallVecError::AllocationError(layout)) => assert!(layout.size() > 0),
        Err(SmallVecError::CapacityOverflow) => {
            panic!("expected AllocationError, got CapacityOverflow")
        }
        Ok(_) => panic!("expected AllocationError, the allocation succeeded")
    }
}

fn assert_capacity_overflow<Value>(result: Result<Value, SmallVecError>) {
    assert!(
        matches!(result, Err(SmallVecError::CapacityOverflow)),
        "expected CapacityOverflow"
    );
}

/// Everything observable about a vector, to prove a failed call changed
/// nothing.
#[derive(Debug, PartialEq, Eq)]
struct Snapshot {
    length: usize,
    capacity: usize,
    spilled: bool,
    pointer: usize,
    contents: Vec<u32>
}

fn snapshot<const N: usize>(v: &SmallVec<u32, N, &Counting>) -> Snapshot {
    Snapshot {
        length: v.len(),
        capacity: v.capacity(),
        spilled: v.spilled(),
        pointer: v.as_ptr().addr(),
        contents: v.to_vec()
    }
}

#[test]
fn failed_allocation_leaves_an_inline_vec_unchanged() {
    let alloc = Counting::new();
    let mut v: SmallVec<u32, 4, &Counting> = SmallVec::new_in(&alloc);
    v.extend([1, 2, 3, 4]);
    let before = snapshot(&v);
    assert!(!before.spilled);

    alloc.fail_next();
    assert_allocation_error(v.try_reserve(1));
    assert_eq!(snapshot(&v), before);

    alloc.fail_next();
    assert_allocation_error(v.try_reserve_exact(10));
    assert_eq!(snapshot(&v), before);

    alloc.fail_next();
    assert_allocation_error(v.try_grow(8));
    assert_eq!(snapshot(&v), before);

    assert_eq!(alloc.live(), 0);
    // And it still works afterwards.
    v.push(5);
    assert!(v.spilled());
    drop(v);
    alloc.assert_balanced();
}

#[test]
fn failed_allocation_leaves_a_spilled_vec_unchanged() {
    let alloc = Counting::new();
    let mut v: SmallVec<u32, 2, &Counting> = SmallVec::new_in(&alloc);
    v.extend(0..6);
    let before = snapshot(&v);
    assert!(before.spilled);
    assert_eq!(alloc.live(), 1);

    alloc.fail_next();
    assert_allocation_error(v.try_reserve(before.capacity));
    assert_eq!(snapshot(&v), before);

    alloc.fail_next();
    assert_allocation_error(v.try_reserve_exact(before.capacity));
    assert_eq!(snapshot(&v), before);

    alloc.fail_next();
    assert_allocation_error(v.try_grow(before.capacity * 2));
    assert_eq!(snapshot(&v), before);

    // The old block is still the only live one: nothing lost, nothing freed.
    assert_eq!(alloc.live(), 1);
    v.push(6);
    assert_eq!(v.len(), 7);
    drop(v);
    alloc.assert_balanced();
}

#[test]
fn try_with_capacity_in_reports_allocation_errors() {
    let alloc = Counting::new();
    alloc.fail_next();
    assert_allocation_error(SmallVec::<u32, 2, &Counting>::try_with_capacity_in(
        10, &alloc
    ));
    assert_eq!(alloc.live(), 0);

    // A capacity that fits inline never asks the allocator.
    alloc.set_fail_all(true);
    let calls = alloc.calls();
    let v = SmallVec::<u32, 2, &Counting>::try_with_capacity_in(2, &alloc).unwrap();
    assert!(!v.spilled());
    assert_eq!(alloc.calls(), calls);
    alloc.set_fail_all(false);

    let v = SmallVec::<u32, 2, &Counting>::try_with_capacity_in(10, &alloc).unwrap();
    assert!(v.spilled());
    assert_eq!(v.capacity(), 10);
}

// ------------------------------------------------------------- overflow

#[test]
fn capacity_overflow_never_reaches_the_allocator() {
    let alloc = Counting::new();
    let mut v: SmallVec<u32, 2, &Counting> = SmallVec::new_in(&alloc);
    v.extend([1, 2, 3]);
    let before = snapshot(&v);
    let calls = alloc.calls();

    // len + additional overflows
    assert_capacity_overflow(v.try_reserve(usize::MAX));
    assert_capacity_overflow(v.try_reserve_exact(usize::MAX));

    // 2^k + 1 overflows in the power-of-two round-up
    assert_capacity_overflow(v.try_reserve(usize::MAX / 2 + 2));

    // Layout::array overflows: more than isize::MAX bytes
    assert_capacity_overflow(v.try_reserve_exact(isize::MAX as usize / 2));
    assert_capacity_overflow(v.try_grow(usize::MAX));
    assert_capacity_overflow(SmallVec::<u32, 2, &Counting>::try_with_capacity_in(
        usize::MAX,
        &alloc
    ));

    assert_eq!(snapshot(&v), before);
    assert_eq!(alloc.calls(), calls);
}

// ---------------------------------------------------------- ownership

#[test]
fn allocator_moves_through_into_iter_and_into_vec() {
    // IntoIter
    let alloc = Counting::new();
    let state = alloc.0.clone();
    let mut v: SmallVec<u32, 2, Counting> = SmallVec::new_in(alloc);
    v.extend(0..6);
    let iterator = v.into_iter();
    assert_eq!((state.borrow().clones, state.borrow().drops), (0, 0));
    drop(iterator);
    assert_eq!((state.borrow().clones, state.borrow().drops), (0, 1));

    // Vec, spilled and inline
    for count in [6, 1] {
        let alloc = Counting::new();
        let state = alloc.0.clone();
        let mut v: SmallVec<u32, 2, Counting> = SmallVec::new_in(alloc);
        v.extend(0..count);
        let vec: Vec<u32, Counting> = v.into();
        assert_eq!((state.borrow().clones, state.borrow().drops), (0, 0));
        drop(vec);
        assert_eq!((state.borrow().clones, state.borrow().drops), (0, 1));
    }
}

#[test]
fn allocator_is_cloned_by_clone_and_split_off() {
    let alloc = Counting::new();
    let state = alloc.0.clone();
    let mut v: SmallVec<u32, 2, Counting> = SmallVec::new_in(alloc);
    v.extend(0..6);

    let copy = v.clone();
    assert_eq!(state.borrow().clones, 1);

    let tail = v.split_off(3);
    assert_eq!(state.borrow().clones, 2);
    assert_eq!(tail.to_vec(), [3, 4, 5]);
    assert_eq!(copy.to_vec(), [0, 1, 2, 3, 4, 5]);

    drop((v, copy, tail));
    assert_eq!(state.borrow().drops, 3);
    assert!(state.borrow().live.is_empty());
    assert!(state.borrow().mismatches.is_empty());
}

#[cfg(feature = "internals")]
#[test]
#[allow(deprecated)]
fn allocator_moves_through_parts() {
    let alloc = Counting::new();
    let state = alloc.0.clone();
    let mut v: SmallVec<u32, 2, Counting> = SmallVec::new_in(alloc);
    v.extend(0..6);

    let (length, raw, allocator) = v.into_parts_with_allocator();
    assert_eq!((state.borrow().clones, state.borrow().drops), (0, 0));

    // SAFETY: the parts come straight from `into_parts_with_allocator`.
    let rebuilt = unsafe { SmallVec::<u32, 2, Counting>::parts_in(length, raw, allocator) };
    assert_eq!(rebuilt.to_vec(), [0, 1, 2, 3, 4, 5]);
    drop(rebuilt);
    assert_eq!((state.borrow().clones, state.borrow().drops), (0, 1));
    assert!(state.borrow().live.is_empty());
}

// ------------------------------------------------- shrink and grow exactly

#[test]
fn shrink_to_fit_keeps_a_spilled_heap_spilled() {
    let alloc = Counting::new();
    let mut v: SmallVec<u32, 4, &Counting> = SmallVec::with_capacity_in(16, &alloc);
    v.extend(0..6);
    assert_eq!(v.capacity(), 16);

    v.shrink_to_fit();
    assert!(v.spilled());
    assert_eq!(v.capacity(), 6);
    assert_eq!(v.to_vec(), [0, 1, 2, 3, 4, 5]);

    // Already tight: no allocator call.
    let calls = alloc.calls();
    v.shrink_to_fit();
    assert_eq!(alloc.calls(), calls);

    drop(v);
    alloc.assert_balanced();
}

#[test]
fn shrink_to_fit_unspills_when_the_items_fit_inline() {
    let alloc = Counting::new();
    let mut v: SmallVec<u32, 4, &Counting> = SmallVec::with_capacity_in(16, &alloc);
    v.extend(0..3);
    assert!(v.spilled());
    v.shrink_to_fit();
    assert!(!v.spilled());
    assert_eq!(v.capacity(), 4);
    assert_eq!(v.to_vec(), [0, 1, 2]);
    // The heap block was freed.
    alloc.assert_balanced();
}

#[test]
fn shrink_to_branches() {
    let alloc = Counting::new();

    // not spilled: nothing happens
    let mut inline: SmallVec<u32, 4, &Counting> = SmallVec::new_in(&alloc);
    inline.extend(0..3);
    inline.shrink_to(0);
    assert!(!inline.spilled());
    assert_eq!(alloc.calls(), 0);

    let mut v: SmallVec<u32, 4, &Counting> = SmallVec::with_capacity_in(16, &alloc);
    v.extend(0..6);

    // min_capacity >= capacity: nothing happens
    let calls = alloc.calls();
    v.shrink_to(16);
    v.shrink_to(100);
    assert_eq!(v.capacity(), 16);
    assert_eq!(alloc.calls(), calls);

    // target in between: exact capacity, still spilled
    v.shrink_to(10);
    assert!(v.spilled());
    assert_eq!(v.capacity(), 10);

    // min below the length: the length wins
    v.shrink_to(3);
    assert!(v.spilled());
    assert_eq!(v.capacity(), 6);
    assert_eq!(v.to_vec(), [0, 1, 2, 3, 4, 5]);

    // target at most INLINE: un-spills and frees the heap
    v.truncate(2);
    v.shrink_to(0);
    assert!(!v.spilled());
    assert_eq!(v.capacity(), 4);
    assert_eq!(v.to_vec(), [0, 1]);
    assert_eq!(alloc.live(), 0);
    assert!(alloc.mismatches().is_empty());
}

#[test]
fn shrink_to_fit_on_a_spilled_empty_vec_without_inline_capacity() {
    let alloc = Counting::new();
    let mut v: SmallVec<u32, 0, &Counting> = SmallVec::with_capacity_in(8, &alloc);
    assert!(v.spilled());
    v.shrink_to_fit();
    assert!(!v.spilled());
    assert_eq!(v.capacity(), 0);
    alloc.assert_balanced();
}

#[test]
fn grow_reallocates_down_to_exactly_n() {
    let alloc = Counting::new();
    let mut v: SmallVec<u32, 4, &Counting> = SmallVec::with_capacity_in(16, &alloc);
    v.extend(0..6);

    // INLINE < n < capacity
    v.grow(10);
    assert!(v.spilled());
    assert_eq!(v.capacity(), 10);

    // n at most the length is a no-op
    let calls = alloc.calls();
    v.grow(6);
    v.grow(0);
    assert_eq!(v.capacity(), 10);
    assert_eq!(alloc.calls(), calls);

    // n <= INLINE un-spills when the items fit
    v.truncate(3);
    v.grow(4);
    assert!(!v.spilled());
    assert_eq!(v.capacity(), 4);
    assert_eq!(v.to_vec(), [0, 1, 2]);
    alloc.assert_balanced();
}

// ------------------------------------------------------- growth policy

#[test]
fn reserve_follows_the_growth_policy_exactly() {
    // new capacity = next_power_of_two(max(len + additional, 2 * capacity))
    // (length, additional, expected capacity, INLINE)
    let cases: [(usize, usize, usize, usize); 8] = [
        (4, 1, 8, 4),
        (3, 1, 8, 3),
        (3, 20, 32, 3),
        (8, 1, 16, 2),
        (5, 1, 16, 2),
        (0, 1, 1, 0),
        (1, 1, 2, 0),
        (2, 3, 8, 0)
    ];
    for (length, additional, expected, inline_capacity) in cases {
        let (capacity, spilled) = match inline_capacity {
            4 => reserve_with::<4>(length, additional),
            3 => reserve_with::<3>(length, additional),
            2 => reserve_with::<2>(length, additional),
            _ => reserve_with::<0>(length, additional)
        };
        assert_eq!(
            capacity, expected,
            "INLINE = {inline_capacity}, len = {length}, reserve({additional})"
        );
        assert_eq!(spilled, expected > inline_capacity);
    }
}

/// Fills a vec to exactly `length` items with the smallest capacity that
/// holds them, then reserves.
fn reserve_with<const N: usize>(length: usize, additional: usize) -> (usize, bool) {
    let mut v: SmallVec<u8, N> = SmallVec::new();
    v.extend((0..length).map(|index| index as u8));
    // Make capacity == length for spilled vecs so doubling is observable.
    v.shrink_to_fit();
    v.reserve(additional);
    (v.capacity(), v.spilled())
}

#[test]
fn reserve_exact_is_exact() {
    let mut v: SmallVec<u8, 3> = SmallVec::from([1, 2, 3]);
    v.reserve_exact(4);
    assert_eq!(v.capacity(), 7);
    assert!(v.spilled());

    // Enough room already: no change.
    v.reserve_exact(4);
    assert_eq!(v.capacity(), 7);
    v.reserve_exact(0);
    assert_eq!(v.capacity(), 7);

    v.push(4);
    v.reserve_exact(10);
    assert_eq!(v.capacity(), 14);
}

#[test]
fn pushes_double_the_capacity() {
    let mut v: SmallVec<u8, 2> = SmallVec::new();
    let mut capacities = vec![v.capacity()];
    for index in 0..17 {
        v.push(index);
        if capacities.last() != Some(&v.capacity()) {
            capacities.push(v.capacity());
        }
    }
    assert_eq!(capacities, [2, 4, 8, 16, 32]);

    // Without inline capacity the first allocation holds one item.
    let mut v: SmallVec<u8, 0> = SmallVec::new();
    let mut capacities = vec![v.capacity()];
    for index in 0..9 {
        v.push(index);
        if capacities.last() != Some(&v.capacity()) {
            capacities.push(v.capacity());
        }
    }
    assert_eq!(capacities, [0, 1, 2, 4, 8, 16]);
}
