//! Zero-sized items, `INLINE = 0`, alignment, range panics and `Vec`/`Box`
//! buffer identity (smallvec#941).
//!
//! Layout symmetry with the allocator is in `tests/allocator.rs`, and drop
//! counts on panicking paths in `tests/panic_safety.rs`.
use {
    smallvec::{
        SmallVec,
        SmallVecError
    },
    std::{
        cell::Cell,
        ops::Bound,
        panic::{
            AssertUnwindSafe,
            catch_unwind
        },
        ptr::NonNull
    }
};

#[track_caller]
fn assert_panics(f: impl FnOnce()) {
    assert!(
        catch_unwind(AssertUnwindSafe(f)).is_err(),
        "expected a panic"
    );
}

fn panic_message(f: impl FnOnce()) -> String {
    let payload = catch_unwind(AssertUnwindSafe(f)).expect_err("expected a panic");
    match payload.downcast::<String>() {
        Ok(message) => *message,
        Err(payload) => payload
            .downcast::<&'static str>()
            .map(|message| (*message).to_owned())
            .expect("panic payload is not a string")
    }
}

// ------------------------------------------------------------------ ZSTs

thread_local! {
    static DROPS: Cell<usize> = const { Cell::new(0) };
}

/// A zero-sized item with a `Drop` impl, counted per test thread.
#[derive(Debug)]
struct Zst;

impl Drop for Zst {
    fn drop(&mut self) { DROPS.with(|drops| drops.set(drops.get() + 1)); }
}

fn drops() -> usize { DROPS.with(Cell::get) }

fn reset_drops() { DROPS.with(|drops| drops.set(0)); }

#[test]
fn zst_never_spills() {
    for inline in [0, 1, 4] {
        // `INLINE` is a const generic, so spell the cases out.
        let (spilled, capacity) = match inline {
            0 => zst_after_pushes::<0>(),
            1 => zst_after_pushes::<1>(),
            _ => zst_after_pushes::<4>()
        };
        assert!(!spilled, "INLINE = {inline}");
        assert_eq!(capacity, usize::MAX, "INLINE = {inline}");
    }
}

fn zst_after_pushes<const N: usize>() -> (bool, usize) {
    let mut v: SmallVec<(), N> = SmallVec::new();
    assert_eq!(v.capacity(), usize::MAX);
    for _ in 0..100 {
        v.push(());
    }
    (v.spilled(), v.capacity())
}

#[test]
fn zst_with_drop_in_every_mutator() {
    reset_drops();
    let mut v: SmallVec<Zst, 2> = SmallVec::new();

    for _ in 0..5 {
        v.push(Zst);
    }
    assert_eq!((v.len(), drops()), (5, 0));

    drop(v.pop());
    assert_eq!((v.len(), drops()), (4, 1));

    v.insert(1, Zst);
    v.insert(5, Zst);
    assert_eq!((v.len(), drops()), (6, 1));

    drop(v.remove(2));
    drop(v.swap_remove(0));
    assert_eq!((v.len(), drops()), (4, 3));

    v.truncate(3);
    assert_eq!((v.len(), drops()), (3, 4));
    v.truncate(10);
    assert_eq!((v.len(), drops()), (3, 4));

    let mut calls = 0;
    v.retain(|_| {
        calls += 1;
        calls != 2
    });
    assert_eq!((v.len(), drops()), (2, 5));

    v.clear();
    assert_eq!((v.len(), drops()), (0, 7));
    assert!(!v.spilled());
}

#[test]
fn zst_capacity_calls() {
    let v: SmallVec<(), 2> = SmallVec::with_capacity(usize::MAX);
    assert!(!v.spilled());
    assert_eq!(v.capacity(), usize::MAX);

    let mut v: SmallVec<(), 2> = SmallVec::from([(), ()]);
    v.shrink_to_fit();
    v.shrink_to(0);
    v.reserve(1000);
    v.reserve_exact(1000);
    assert!(!v.spilled());
    assert_eq!((v.len(), v.capacity()), (2, usize::MAX));
}

#[test]
fn zst_leak_panics() {
    let message = panic_message(|| _ = SmallVec::<(), 2>::new().leak());
    assert!(message.contains("inline"), "{message}");
}

#[test]
fn zst_length_overflow_panics_instead_of_wrapping() {
    // A ZST vec may legally have any length up to `usize::MAX`. `()` has no
    // drop glue, so dropping such a vec is free.
    let mut v: SmallVec<(), 2> = SmallVec::new();
    // SAFETY: ZSTs need no storage and `()` has no invariants.
    unsafe { v.set_len(usize::MAX) };
    assert_eq!(v.len(), usize::MAX);

    assert!(matches!(
        v.try_reserve(1),
        Err(SmallVecError::CapacityOverflow)
    ));
    assert!(matches!(
        v.try_reserve_exact(1),
        Err(SmallVecError::CapacityOverflow)
    ));
    assert!(v.try_reserve(0).is_ok());

    assert_panics(|| v.push(()));
    assert_eq!(v.len(), usize::MAX);

    let mut other: SmallVec<(), 2> = SmallVec::from([()]);
    assert_panics(|| v.append(&mut other));

    // SAFETY: shrinking is always fine.
    unsafe { v.set_len(0) };
}

// ----------------------------------------------------------- INLINE = 0

#[test]
fn no_inline_capacity_shapes() {
    let mut v: SmallVec<String, 0> = SmallVec::new();
    assert!(!v.spilled());
    assert_eq!(v.capacity(), 0);
    assert!(v.is_empty());
    assert_eq!(v.pop(), None);

    // insert into an empty vec spills at once
    v.insert(0, "b".to_owned());
    assert!(v.spilled());
    v.insert(0, "a".to_owned());
    v.insert(2, "d".to_owned());
    v.insert(2, "c".to_owned());
    assert_eq!(v.as_ref(), ["a", "b", "c", "d"]);

    let drained: Vec<String> = v.drain(1..3).collect();
    assert_eq!(drained, ["b", "c"]);
    assert_eq!(v.as_ref(), ["a", "d"]);

    // popping everything leaves a spilled, empty vec
    v.pop();
    v.pop();
    assert!(v.is_empty());
    assert!(v.spilled());

    v.extend(["x".to_owned(), "y".to_owned(), "z".to_owned()]);
    assert_eq!(v.into_iter().rev().collect::<Vec<_>>(), ["z", "y", "x"]);
}

// ------------------------------------------------------------- alignment

trait Make {
    fn make(index: usize) -> Self;
}

impl Make for u8 {
    fn make(index: usize) -> Self { index as u8 }
}

#[repr(align(8))]
struct Align8(#[allow(dead_code, reason = "only the alignment matters")] u8);

impl Make for Align8 {
    fn make(index: usize) -> Self { Align8(index as u8) }
}

#[repr(align(64))]
struct Align64(#[allow(dead_code, reason = "only the alignment matters")] u8);

impl Make for Align64 {
    fn make(index: usize) -> Self { Align64(index as u8) }
}

fn assert_aligned<Item, const N: usize>(v: &SmallVec<Item, N>, when: &str) {
    assert_eq!(
        v.as_ptr().addr() % align_of::<Item>(),
        0,
        "{} items, INLINE = {N}, {when}",
        align_of::<Item>()
    );
}

fn alignment_holds<Item: Make, const N: usize>() {
    let mut v: SmallVec<Item, N> = SmallVec::new();
    assert_aligned(&v, "empty");
    if N == 0 {
        // The dangling pointer does not depend on where the vec lives.
        assert_eq!(
            v.as_ptr(),
            NonNull::<Item>::dangling().as_ptr().cast_const()
        );
    }

    for index in 0..N {
        v.push(Item::make(index));
        assert_aligned(&v, "inline");
        assert!(!v.spilled());
    }
    for index in 0..5 {
        v.push(Item::make(index));
        assert_aligned(&v, "spilled");
    }
    assert!(v.spilled());

    // `as_ptr` and `as_mut_ptr` agree, moved or not.
    let moved = Box::new(v);
    assert_aligned(&moved, "boxed");
}

#[test]
fn pointers_are_aligned() {
    alignment_holds::<u8, 0>();
    alignment_holds::<u8, 1>();
    alignment_holds::<u8, 3>();
    alignment_holds::<Align8, 0>();
    alignment_holds::<Align8, 1>();
    alignment_holds::<Align8, 3>();
    alignment_holds::<Align64, 0>();
    alignment_holds::<Align64, 1>();
    alignment_holds::<Align64, 3>();
}

// ---------------------------------------------------- range panic messages

#[test]
fn range_panic_messages() {
    let message = |range: (Bound<usize>, Bound<usize>)| {
        let mut v: SmallVec<u8, 4> = SmallVec::from([1, 2, 3, 4]);
        panic_message(|| drop(v.drain(range)))
    };

    assert_eq!(
        message((Bound::Included(3), Bound::Excluded(2))),
        "slice index starts at 3 but ends at 2"
    );
    assert_eq!(
        message((Bound::Unbounded, Bound::Excluded(5))),
        "range end index 5 out of range for slice of length 4"
    );
    assert_eq!(
        message((Bound::Unbounded, Bound::Included(4))),
        "range end index 5 out of range for slice of length 4"
    );
    assert_eq!(
        message((Bound::Excluded(usize::MAX), Bound::Unbounded)),
        "attempted to index slice from after maximum usize"
    );
    assert_eq!(
        message((Bound::Unbounded, Bound::Included(usize::MAX))),
        "attempted to index slice up to maximum usize"
    );
}

// ------------------------------------------- Vec / Box buffer identity

#[test]
fn from_vec_adopts_the_buffer_when_it_cannot_be_inline() {
    // large capacity, small length
    let mut vec: Vec<u32> = Vec::with_capacity(100);
    vec.extend([1, 2, 3]);
    let (pointer, capacity) = (vec.as_ptr(), vec.capacity());
    let small: SmallVec<u32, 4> = vec.into();
    assert!(small.spilled());
    assert_eq!(small.as_ptr(), pointer);
    assert_eq!(small.capacity(), capacity);
    assert_eq!(small.as_ref(), [1, 2, 3]);

    // capacity INLINE + 1 is the smallest buffer that is adopted
    let mut vec: Vec<u32> = Vec::with_capacity(5);
    vec.extend([1, 2]);
    let (pointer, capacity) = (vec.as_ptr(), vec.capacity());
    let small: SmallVec<u32, 4> = vec.into();
    assert!(small.spilled());
    assert_eq!(small.as_ptr(), pointer);
    assert_eq!(small.capacity(), capacity);
}

#[test]
fn from_vec_moves_a_buffer_that_fits_inline() {
    // capacity exactly INLINE: moved inline, the heap buffer is freed
    let mut vec: Vec<u32> = Vec::with_capacity(4);
    vec.extend([1, 2, 3, 4]);
    let small: SmallVec<u32, 4> = vec.into();
    assert!(!small.spilled());
    assert_eq!(small.capacity(), 4);
    assert_eq!(small.as_ref(), [1, 2, 3, 4]);

    let small: SmallVec<u32, 4> = Vec::<u32>::new().into();
    assert!(!small.spilled());
    assert!(small.is_empty());
}

#[test]
fn from_vec_without_inline_capacity() {
    let mut vec: Vec<u32> = Vec::with_capacity(3);
    vec.extend([1, 2]);
    let (pointer, capacity) = (vec.as_ptr(), vec.capacity());
    let small: SmallVec<u32, 0> = vec.into();
    assert!(small.spilled());
    assert_eq!(small.as_ptr(), pointer);
    assert_eq!(small.capacity(), capacity);

    let small: SmallVec<u32, 0> = Vec::<u32>::new().into();
    assert!(!small.spilled());
}

#[test]
fn into_vec_hands_the_buffer_back() {
    // spilled: same buffer
    let mut small: SmallVec<u32, 2> = SmallVec::with_capacity(10);
    small.extend([1, 2, 3]);
    let (pointer, capacity) = (small.as_ptr(), small.capacity());
    let vec: Vec<u32> = small.into();
    assert_eq!(vec.as_ptr(), pointer);
    assert_eq!(vec.capacity(), capacity);
    assert_eq!(vec, [1, 2, 3]);

    // inline: a fresh vec that is exactly as big as the contents
    let small: SmallVec<u32, 8> = SmallVec::from([1, 2, 3]);
    let vec: Vec<u32> = small.into();
    assert_eq!(vec.capacity(), 3);
    assert_eq!(vec, [1, 2, 3]);
}

#[test]
fn box_round_trip() {
    let boxed: Box<[u32]> = (0..10).collect();
    let pointer = boxed.as_ptr();
    let small: SmallVec<u32, 4> = boxed.into();
    assert!(small.spilled());
    assert_eq!(small.as_ptr(), pointer);
    assert_eq!(small.capacity(), 10);

    // len == capacity, so shrinking to a box keeps the buffer
    let boxed: Box<[u32]> = small.into();
    assert_eq!(boxed.as_ptr(), pointer);
    assert_eq!(&*boxed, (0..10).collect::<Vec<_>>());

    // inline and a spilled vec with spare capacity keep their contents
    let boxed: Box<[u32]> = SmallVec::<u32, 8>::from([1, 2, 3]).into();
    assert_eq!(&*boxed, [1, 2, 3]);
    let mut small: SmallVec<u32, 2> = SmallVec::with_capacity(20);
    small.extend([1, 2, 3]);
    let boxed: Box<[u32]> = small.into();
    assert_eq!(&*boxed, [1, 2, 3]);
}
