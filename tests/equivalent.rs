use {
    equivalent::{
        Comparable,
        Equivalent
    },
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

struct Key(&'static str);
struct Query(&'static str);

impl Equivalent<Key> for Query {
    fn equivalent(&self, key: &Key) -> bool { self.0.eq_ignore_ascii_case(key.0) }
}

#[test]
fn equivalent_slice() {
    let query: SmallVec<Query, 2> = SmallVec::from([Query("foo"), Query("bar")]);
    let key = [Key("FOO"), Key("BAR")];

    assert!(query.equivalent(&key[..]));
}

#[test]
fn equivalent_length_mismatch() {
    let query: SmallVec<Query, 2> = SmallVec::from([Query("foo")]);

    assert!(!query.equivalent(&[Key("foo"), Key("bar")][..]));
}

/// `Equivalent` and `Comparable` of `$left` against `$right`, and, with
/// `both`, of `$right` against `$left` too (the slice impls only exist with
/// the `SmallVec` on the left).
macro_rules! check {
    (left $left:expr, $right:expr, $equal:expr, $ordering:expr) => {{
        let ordering: Ordering = $ordering;
        assert_eq!($left.equivalent(&$right), $equal, "{:?}.equivalent({:?})", $left, $right);
        assert_eq!($left.compare(&$right), ordering, "{:?}.compare({:?})", $left, $right);
    }};
    (both $left:expr, $right:expr, $equal:expr, $ordering:expr) => {{
        let ordering: Ordering = $ordering;
        check!(left $left, $right, $equal, ordering);
        assert_eq!($right.equivalent(&$left), $equal, "{:?}.equivalent({:?})", $right, $left);
        assert_eq!($right.compare(&$left), ordering.reverse(), "{:?}.compare({:?})", $right, $left);
    }};
}

macro_rules! all_cases {
    ($mode:ident $small:expr, $make:ident) => {{
        // `$small` is `[1, 2, 3]`
        check!($mode $small, $make!(1i32, 2, 3), true, Equal);
        check!($mode $small, $make!(1i32, 2), false, Greater);
        check!($mode $small, $make!(1i32, 2, 3, 4), false, Less);
        check!($mode $small, $make!(1i32, 2, 4), false, Less);
        check!($mode $small, $make!(1i32, 2, 0), false, Greater);
    }};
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

fn every_right_hand_type<const N: usize>(small: &SmallVec<i32, N>) {
    all_cases!(left * small, slice_ref);
    all_cases!(left * small, slice_mut);
    all_cases!(both * small, array);
    all_cases!(both * small, array_ref);
    all_cases!(both * small, array_mut);
    all_cases!(both * small, vector);
    all_cases!(both * small, boxed);
    all_cases!(both * small, cow_borrowed);
    all_cases!(both * small, cow_owned);
}

#[test]
fn equivalent_and_comparable_against_every_right_hand_type() {
    let inline = SmallVec::<i32, 4>::from([1, 2, 3]);
    let spilled = SmallVec::<i32, 2>::from([1, 2, 3]);
    assert!(!inline.spilled() && spilled.spilled());
    every_right_hand_type(&inline);
    every_right_hand_type(&spilled);
}

// `Comparable` is not slice comparison with extra steps: the first
// difference wins before length does, and a strict prefix is less.
#[test]
fn comparable_first_difference_beats_length() {
    let small = SmallVec::<i32, 4>::from([1, 9]);
    assert_eq!(small.compare(&[1, 2, 3][..]), Greater);
    assert_eq!(
        SmallVec::<i32, 4>::from([1, 2]).compare(&[1, 2, 3][..]),
        Less
    );
    assert_eq!(
        SmallVec::<i32, 4>::from([1, 2, 3]).compare(&[1, 2][..]),
        Greater
    );
    let empty: &[i32] = &[];
    assert_eq!(SmallVec::<i32, 4>::new().compare(empty), Equal);
    assert_eq!(SmallVec::<i32, 4>::new().compare(&[0][..]), Less);
}

/// `[1, 2, 3]` stored as two non-empty slices.
fn wrapped_deque() -> VecDeque<i32> {
    let mut deque = VecDeque::with_capacity(4);
    for item in [0, 0, 1, 2] {
        deque.push_back(item);
    }
    deque.pop_front();
    deque.pop_front();
    deque.push_back(3);
    assert!(!deque.as_slices().1.is_empty(), "contents must wrap around");
    deque
}

#[test]
fn equivalent_and_comparable_with_a_wrapped_vecdeque() {
    let deque = wrapped_deque();
    for spilled in [false, true] {
        let make = |items: &[i32]| -> SmallVec<i32, 4> {
            let mut vec: SmallVec<i32, 4> = items.iter().copied().collect();
            if spilled {
                vec.reserve_exact(100);
            }
            vec
        };

        check!(both make(&[1, 2, 3]), deque, true, Equal);
        check!(both make(&[1, 2]), deque, false, Less);
        check!(both make(&[1]), deque, false, Less);
        check!(both make(&[1, 2, 3, 4]), deque, false, Greater);
        check!(both make(&[1, 2, 4]), deque, false, Greater);
        check!(both make(&[1, 3, 0]), deque, false, Greater);
        check!(both make(&[0, 9, 9]), deque, false, Less);
        // first difference beats length across the wrap boundary
        check!(both make(&[1, 9]), deque, false, Greater);
    }
}
