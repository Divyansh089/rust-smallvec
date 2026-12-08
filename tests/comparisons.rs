//! Comparison and conversion impls (smallvec#942).
//!
//! Most impls are macro-generated and forward to slice comparison, so this
//! does not re-test slice semantics. What can go wrong is a missing or
//! mistyped impl (wrong right-hand type, swapped `==` / `<` arms): one table
//! drives every (left, right) pair once, in both directions.
use {
    smallvec::SmallVec,
    std::{
        borrow::Cow,
        cmp::Ordering::{
            self,
            Equal,
            Greater,
            Less
        },
        collections::VecDeque
    }
};

/// `$left == $right`, `$right == $left`, and `partial_cmp` both ways.
macro_rules! check {
    ($left:expr, $right:expr, $equal:expr, $ordering:expr) => {{
        let ordering: Ordering = $ordering;
        assert_eq!(
            $left == $right,
            $equal,
            "{} == {}",
            stringify!($left),
            stringify!($right)
        );
        assert_eq!(
            $right == $left,
            $equal,
            "{} == {}",
            stringify!($right),
            stringify!($left)
        );
        assert_eq!(
            $left.partial_cmp(&$right),
            Some(ordering),
            "{} <=> {}",
            stringify!($left),
            stringify!($right)
        );
        assert_eq!(
            $right.partial_cmp(&$left),
            Some(ordering.reverse()),
            "{} <=> {}",
            stringify!($right),
            stringify!($left)
        );
    }};
}

/// Runs `check!` for the equal, shorter, longer and differing-element cases,
/// building the right-hand side with `$make`, a macro taking the items.
macro_rules! all_cases {
    ($small:expr, $make:ident) => {{
        // `$small` is `[1, 2, 3]`
        check!($small, $make!(1i32, 2, 3), true, Equal);
        check!($small, $make!(1i32, 2), false, Greater);
        check!($small, $make!(1i32, 2, 3, 4), false, Less);
        check!($small, $make!(1i32, 2, 4), false, Less);
        check!($small, $make!(1i32, 2, 0), false, Greater);
        check!($small, $make!(0i32, 9, 9, 9), false, Greater);
    }};
}

macro_rules! slice {
    ($($item:expr),*) => { *[$($item),*].as_slice() };
}

macro_rules! slice_ref {
    ($($item:expr),*) => { &[$($item),*][..] };
}

macro_rules! slice_mut {
    ($($item:expr),*) => { &mut [$($item),*][..] };
}

macro_rules! array {
    ($($item:expr),*) => { [$($item),*] };
}

macro_rules! array_ref {
    ($($item:expr),*) => { &[$($item),*] };
}

macro_rules! array_mut {
    ($($item:expr),*) => { &mut [$($item),*] };
}

macro_rules! vector {
    ($($item:expr),*) => { Vec::from([$($item),*]) };
}

macro_rules! boxed {
    ($($item:expr),*) => { Box::<[i32]>::from([$($item),*]) };
}

macro_rules! cow_borrowed {
    ($($item:expr),*) => { Cow::<[i32]>::Borrowed(&[$($item),*][..]) };
}

macro_rules! cow_owned {
    ($($item:expr),*) => { Cow::<[i32]>::Owned(Vec::from([$($item),*])) };
}

macro_rules! small_same {
    ($($item:expr),*) => { SmallVec::<i32, 4>::from([$($item),*]) };
}

macro_rules! small_other_inline {
    ($($item:expr),*) => { SmallVec::<i32, 1>::from([$($item),*]) };
}

#[test]
fn smallvec_against_every_right_hand_type() {
    // Once with the items inline, once spilled.
    let inline = SmallVec::<i32, 4>::from([1, 2, 3]);
    let spilled = SmallVec::<i32, 2>::from([1, 2, 3]);
    assert!(!inline.spilled() && spilled.spilled());

    all_cases!(inline, slice);
    all_cases!(spilled, slice);
    all_cases!(inline, slice_ref);
    all_cases!(spilled, slice_ref);
    all_cases!(inline, slice_mut);
    all_cases!(spilled, slice_mut);
    all_cases!(inline, array);
    all_cases!(spilled, array);
    all_cases!(inline, array_ref);
    all_cases!(spilled, array_ref);
    all_cases!(inline, array_mut);
    all_cases!(spilled, array_mut);
    all_cases!(inline, vector);
    all_cases!(spilled, vector);
    all_cases!(inline, boxed);
    all_cases!(spilled, boxed);
    all_cases!(inline, cow_borrowed);
    all_cases!(spilled, cow_borrowed);
    all_cases!(inline, cow_owned);
    all_cases!(spilled, cow_owned);
    all_cases!(inline, small_same);
    all_cases!(spilled, small_same);
    // a different INLINE on each side
    all_cases!(inline, small_other_inline);
    all_cases!(spilled, small_other_inline);
}

#[test]
fn ord_and_eq_between_smallvecs_of_one_type() {
    let small = SmallVec::<i32, 2>::from([1, 2, 3]);
    assert_eq!(small.cmp(&SmallVec::from([1, 2, 3])), Equal);
    assert_eq!(small.cmp(&SmallVec::from([1, 2])), Greater);
    assert_eq!(small.cmp(&SmallVec::from([1, 3])), Less);
    assert_eq!(SmallVec::<i32, 2>::new().cmp(&small), Less);
}

// ---------------------------------------------------------------- VecDeque

/// `[1, 2, 3]` stored as two non-empty slices.
fn wrapped_deque() -> VecDeque<i32> {
    let mut deque = VecDeque::with_capacity(4);
    for item in [0, 0, 1, 2] {
        deque.push_back(item);
    }
    deque.pop_front();
    deque.pop_front();
    deque.push_back(3);
    let (first, second) = deque.as_slices();
    assert!(
        !first.is_empty() && !second.is_empty(),
        "contents must wrap around, got {first:?} and {second:?}"
    );
    deque
}

#[test]
fn wrapped_vecdeque_against_smallvec() {
    let deque = wrapped_deque();
    for spilled in [false, true] {
        let make = |items: &[i32]| -> SmallVec<i32, 4> {
            let mut vec: SmallVec<i32, 4> = items.iter().copied().collect();
            if spilled {
                vec.reserve_exact(100);
            }
            vec
        };

        check!(make(&[1, 2, 3]), deque, true, Equal);
        // the split point of the deque falls inside, before and after the
        // other side
        check!(make(&[1, 2]), deque, false, Less);
        check!(make(&[1]), deque, false, Less);
        check!(make(&[]), deque, false, Less);
        check!(make(&[1, 2, 3, 4]), deque, false, Greater);
        check!(make(&[1, 2, 3, 4, 5, 6]), deque, false, Greater);
        check!(make(&[1, 2, 4]), deque, false, Greater);
        check!(make(&[1, 3, 0]), deque, false, Greater);
        check!(make(&[0, 9, 9]), deque, false, Less);
    }
}

#[test]
fn vecdeque_equal_in_both_slice_shapes() {
    // A contiguous deque with the same items is equal to the wrapped one's
    // SmallVec, whichever way the deque is laid out.
    let contiguous: VecDeque<i32> = VecDeque::from([1, 2, 3]);
    let small = SmallVec::<i32, 2>::from([1, 2, 3]);
    assert!(contiguous == small && small == contiguous);
    assert!(wrapped_deque() == small && small == wrapped_deque());
}

// ------------------------------------------------------------------- Cow

#[test]
fn smallvec_into_owned_cow() {
    for items in [&[1, 2, 3][..], &[1, 2, 3, 4, 5, 6][..]] {
        let small: SmallVec<i32, 4> = items.iter().copied().collect();
        let cow: Cow<'_, [i32]> = small.into();
        assert!(matches!(cow, Cow::Owned(_)));
        assert_eq!(&*cow, items);
    }

    let cow: Cow<'_, [i32]> = SmallVec::<i32, 4>::new().into();
    assert!(matches!(&cow, Cow::Owned(vec) if vec.is_empty()));
}
