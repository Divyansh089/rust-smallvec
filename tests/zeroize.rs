use {
    smallvec::SmallVec,
    std::{
        cell::RefCell,
        ptr::NonNull,
        rc::Rc,
        slice::from_raw_parts
    },
    zeroize::Zeroize
};

fn assert_fully_zeroed<const N: usize>(v: &mut SmallVec<u8, N>) {
    assert!(v.is_empty());
    assert!(
        v.spare_capacity_mut()
            .iter()
            .all(|slot| unsafe { slot.assume_init() } == 0)
    );
}

#[test]
fn zeroize_inline() {
    let mut v: SmallVec<u8, 8> = SmallVec::from([1, 2, 3, 4]);
    v.push(5);
    assert!(!v.spilled());

    v.zeroize();

    assert_eq!(v.capacity(), 8);
    assert_fully_zeroed(&mut v);

    // It is still usable.
    v.extend(&[1, 2, 3]);
    assert_eq!(v.as_ref(), &[1, 2, 3]);
}

#[test]
fn zeroize_spilled() {
    let mut v: SmallVec<u8, 8> = SmallVec::from([1, 2, 3, 4, 5, 6, 7, 8]);
    v.push(9);
    assert!(v.spilled());
    let capacity = v.capacity();

    v.zeroize();

    assert!(v.spilled());
    assert_eq!(v.capacity(), capacity);
    assert_fully_zeroed(&mut v);

    v.extend(&[10, 11]);
    assert_eq!(v.as_ref(), &[10, 11]);
}

#[test]
fn zeroize_empty() {
    let mut v: SmallVec<u8, 4> = SmallVec::new();

    v.zeroize();

    assert_eq!(v.capacity(), 4);
    assert_fully_zeroed(&mut v);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Event {
    Zeroized(usize),
    Dropped(usize)
}

/// Records when it is zeroized and when it is dropped.
struct Probe {
    id: usize,
    events: Rc<RefCell<Vec<Event>>>
}

impl Zeroize for Probe {
    fn zeroize(&mut self) { self.events.borrow_mut().push(Event::Zeroized(self.id)); }
}

impl Drop for Probe {
    fn drop(&mut self) { self.events.borrow_mut().push(Event::Dropped(self.id)); }
}

fn probes(count: usize, events: &Rc<RefCell<Vec<Event>>>) -> impl Iterator<Item = Probe> {
    let events = events.clone();
    (0..count).map(move |id| Probe {
        id,
        events: events.clone()
    })
}

/// Every id in `0..count` is zeroized exactly once and dropped exactly once,
/// zeroize first.
#[track_caller]
fn assert_zeroized_then_dropped_once(events: &[Event], count: usize) {
    assert_eq!(events.len(), 2 * count, "events: {events:?}");
    for id in 0..count {
        let position = |wanted: Event| {
            let found: Vec<usize> = events
                .iter()
                .enumerate()
                .filter(|(_, event)| **event == wanted)
                .map(|(index, _)| index)
                .collect();
            assert_eq!(found.len(), 1, "{wanted:?} in {events:?}");
            found[0]
        };
        assert!(
            position(Event::Zeroized(id)) < position(Event::Dropped(id)),
            "item {id} must be zeroized before it is dropped: {events:?}"
        );
    }
}

// `SmallVec::zeroize` must zeroize the elements (as `Vec<Z>` does), not only
// drop them and overwrite their bytes. `u8` cannot tell the two apart, so
// these use an item that records `zeroize()`.
//
// FAILS on current main: `zeroize` calls `clear()` and then overwrites the
// buffer as raw `MaybeUninit<Item>` bytes; `Item::zeroize` is never called.
#[test]
fn zeroize_calls_item_zeroize_inline() {
    let events = Rc::new(RefCell::new(Vec::new()));
    let mut v: SmallVec<Probe, 4> = probes(3, &events).collect();
    assert!(!v.spilled());

    v.zeroize();

    assert!(v.is_empty());
    assert_zeroized_then_dropped_once(&events.borrow(), 3);
    drop(v);
    assert_eq!(
        events.borrow().len(),
        6,
        "dropping the emptied vec drops nothing"
    );
}

// FAILS on current main, for the same reason.
#[test]
fn zeroize_calls_item_zeroize_spilled() {
    let events = Rc::new(RefCell::new(Vec::new()));
    let mut v: SmallVec<Probe, 2> = probes(5, &events).collect();
    assert!(v.spilled());
    let capacity = v.capacity();

    v.zeroize();

    assert!(v.spilled());
    assert_eq!(v.capacity(), capacity);
    assert!(v.is_empty());
    assert_zeroized_then_dropped_once(&events.borrow(), 5);
    drop(v);
    assert_eq!(events.borrow().len(), 10);
}

// Growing copies the inline items to the heap without clearing them, so after
// a spill the inline area past the heap pointer still holds stale items. The
// implementation wipes it; nothing observed that so far.
#[test]
fn zeroize_spilled_wipes_stale_inline_items() {
    // The struct is `repr(C)`: the length word, then the union of the inline
    // buffer and the heap pointer (a fat pointer: two words).
    let inline_start = size_of::<usize>();
    let pointer_end = inline_start + size_of::<NonNull<[u8]>>();
    let inline_end = inline_start + 32;

    let mut v: SmallVec<u8, 32> = SmallVec::from([0xAA; 32]);
    v.push(0xAA);
    assert!(v.spilled());

    let stale = |v: &SmallVec<u8, 32>| {
        // SAFETY: the inline buffer was fully written before the spill, so
        // every byte of the struct is initialized.
        let bytes = unsafe { from_raw_parts((&raw const *v).cast::<u8>(), size_of_val(v)) };
        bytes[pointer_end..inline_end].to_vec()
    };

    // Precondition: the stale items are really there after the spill.
    assert!(!stale(&v).is_empty());
    assert!(stale(&v).iter().all(|&byte| byte == 0xAA));

    v.zeroize();

    assert!(v.spilled());
    assert!(
        stale(&v).iter().all(|&byte| byte == 0),
        "stale inline items survived zeroize"
    );
    assert_fully_zeroed(&mut v);

    // The heap pointer was restored after the inline wipe.
    v.extend([1, 2, 3]);
    assert_eq!(v.as_ref(), &[1, 2, 3]);
}

// Degenerate shapes: the only logic is restoring the heap pointer after the
// inline wipe.
#[test]
fn zeroize_without_inline_capacity() {
    let mut v: SmallVec<u8, 0> = SmallVec::new();
    v.zeroize();
    assert_eq!(v.capacity(), 0);
    assert!(v.is_empty());

    v.extend([1, 2, 3]);
    assert!(v.spilled());
    let capacity = v.capacity();
    let pointer = v.as_ptr();

    v.zeroize();

    assert!(v.spilled());
    assert_eq!(v.capacity(), capacity);
    assert_eq!(v.as_ptr(), pointer, "heap pointer must be restored");
    assert_fully_zeroed(&mut v);

    v.push(7);
    assert_eq!(v.as_ref(), &[7]);
}

#[derive(Debug, PartialEq, Eq)]
struct Unit;

impl Zeroize for Unit {
    fn zeroize(&mut self) {}
}

#[test]
fn zeroize_zst_items() {
    let mut inline: SmallVec<Unit, 4> = (0..10).map(|_| Unit).collect();
    assert_eq!(inline.len(), 10);
    inline.zeroize();
    assert!(inline.is_empty());
    assert!(!inline.spilled());
    assert_eq!(inline.capacity(), usize::MAX);
    inline.push(Unit);
    assert_eq!(inline.len(), 1);

    let mut none: SmallVec<Unit, 0> = (0..3).map(|_| Unit).collect();
    none.zeroize();
    assert!(none.is_empty());
    assert!(!none.spilled());
    assert_eq!(none.capacity(), usize::MAX);
}
