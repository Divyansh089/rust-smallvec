mod common;

use {
    common::{
        DropLog,
        Tracked
    },
    smallvec::SmallVec,
    zerocopy::{
        FromZeros,
        Immutable,
        TryFromBytes
    }
};

#[test]
fn immutable() {
    fn assert_immutable<T: Immutable>() {}
    assert_immutable::<SmallVec<u8, 4>>();
    assert_immutable::<SmallVec<[u32; 3], 0>>();
    assert_immutable::<SmallVec<(), 4>>();
}

#[test]
fn zeroed_is_empty_and_inline() {
    let mut v: SmallVec<String, 4> = FromZeros::new_zeroed();
    assert!(v.is_empty());
    assert!(!v.spilled());
    assert_eq!(v.capacity(), SmallVec::<String, 4>::inline_size());
    for i in 0..10 {
        v.push(i.to_string());
    }
    assert_eq!(v.len(), 10);
}

#[test]
fn zeroed_zst() {
    let v: SmallVec<(), 0> = FromZeros::new_zeroed();
    assert!(v.is_empty());
    assert!(!v.spilled());
}

#[test]
fn zero_method() {
    let mut v: SmallVec<u8, 8> = SmallVec::new();
    v.push(42);
    v.extend([1, 2, 3, 4, 5]);
    assert_eq!(v.len(), 6);

    v.zero();

    assert!(v.is_empty());
    assert!(!v.spilled());
}

#[test]
fn zero_method_zst() {
    let mut v: SmallVec<(), 4> = SmallVec::new();
    for _ in 0..10 {
        v.push(());
    }
    assert_eq!(v.len(), 10);

    v.zero();
    assert!(v.is_empty());
    assert_eq!(v.len(), 0);
}

#[test]
fn zeroed_drop_semantics() {
    use std::sync::Arc;

    let item = Arc::new(42);
    // Ensure dropping an empty zeroed SmallVec does not misbehave.
    {
        let v: SmallVec<Arc<i32>, 4> = FromZeros::new_zeroed();
        drop(v);
    }
    assert_eq!(Arc::strong_count(&item), 1);

    // Ensure pushed elements (both inline and spilled) drop correctly.
    {
        let mut v: SmallVec<Arc<i32>, 4> = FromZeros::new_zeroed();
        v.push(Arc::clone(&item));
        v.push(Arc::clone(&item));
        assert_eq!(Arc::strong_count(&item), 3);
    }
    assert_eq!(Arc::strong_count(&item), 1);

    {
        let mut v: SmallVec<Arc<i32>, 2> = FromZeros::new_zeroed();
        for _ in 0..10 {
            v.push(Arc::clone(&item));
        }
        assert!(v.spilled());
        assert_eq!(Arc::strong_count(&item), 11);
    }
    assert_eq!(Arc::strong_count(&item), 1);
}

// `is_safe` always returns false: only `new_zeroed()` is supported. If it ever
// returned true, arbitrary bytes would become a length tag and a heap pointer,
// which is undefined behaviour.
fn assert_rejects_arbitrary_bytes<Vector: TryFromBytes>() {
    let size = size_of::<Vector>();

    let zeros = vec![0u8; size];
    assert!(
        Vector::try_read_from_bytes(&zeros).is_err(),
        "all-zero bytes"
    );

    let pattern: Vec<u8> = (0..size)
        .map(|index| (index as u8).wrapping_mul(37).wrapping_add(1))
        .collect();
    assert!(
        Vector::try_read_from_bytes(&pattern).is_err(),
        "arbitrary bytes"
    );
}

#[test]
fn try_read_from_bytes_is_always_rejected() {
    assert_rejects_arbitrary_bytes::<SmallVec<u8, 4>>();
    assert_rejects_arbitrary_bytes::<SmallVec<String, 0>>();
    assert_rejects_arbitrary_bytes::<SmallVec<(), 2>>();
}

// `FromZeros::zero` is a plain `ptr::write_bytes` over the struct. On a
// populated vec that forgets the elements and, for a spilled one, leaks the
// heap buffer. The existing `zero_method` test only covers an inline `u8` vec.
//
// FAILS on current main: nothing is dropped. Decision needed: override `zero`
// to drop the contents (this test), or document that it forgets them.
#[test]
fn zero_spilled_drops_items() {
    let log = DropLog::new();
    let mut v: SmallVec<Tracked, 2> = log.items(0..5).into_iter().collect();
    assert!(v.spilled());

    v.zero();

    assert_eq!(
        log.sorted_drops(),
        [0, 1, 2, 3, 4],
        "zero() must drop every item once"
    );
    assert!(v.is_empty());
    assert!(!v.spilled());

    // Empty and reusable.
    v.push(log.item(10));
    assert_eq!(v.len(), 1);
    drop(v);
    assert_eq!(log.sorted_drops(), [0, 1, 2, 3, 4, 10]);
}

#[test]
fn zero_inline_drops_items() {
    let log = DropLog::new();
    let mut v: SmallVec<Tracked, 4> = log.items(0..3).into_iter().collect();
    assert!(!v.spilled());

    v.zero();

    assert_eq!(log.sorted_drops(), [0, 1, 2]);
    assert!(v.is_empty());
}
