//! `malloc-size-of` support (smallvec#943), against fake size functions.
use {
    malloc_size_of::{
        MallocShallowSizeOf,
        MallocSizeOf,
        MallocSizeOfOps
    },
    smallvec::SmallVec,
    std::{
        cell::RefCell,
        ffi::c_void
    }
};

/// What every heap block "measures" in these tests.
const BLOCK: usize = 1000;

thread_local! {
    static ASKED: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

/// The size function the ops are built with: it records which pointer it was
/// asked about and reports `BLOCK` bytes.
unsafe extern "C" fn fake_size(pointer: *const c_void) -> usize {
    ASKED.with(|asked| asked.borrow_mut().push(pointer.addr()));
    BLOCK
}

fn ops() -> MallocSizeOfOps {
    ASKED.with(|asked| asked.borrow_mut().clear());
    MallocSizeOfOps::new(fake_size, None, None)
}

fn asked() -> Vec<usize> { ASKED.with(|asked| asked.borrow().clone()) }

/// An item that owns `self.0` bytes of "heap".
struct Child(usize);

impl MallocSizeOf for Child {
    fn size_of(&self, _ops: &mut MallocSizeOfOps) -> usize { self.0 }
}

#[test]
fn inline_vec_reports_nothing_and_never_asks() {
    let v: SmallVec<Child, 4> = SmallVec::from([Child(0), Child(0)]);
    assert!(!v.spilled());

    let mut ops = ops();
    assert_eq!(v.shallow_size_of(&mut ops), 0);
    assert_eq!(asked(), Vec::<usize>::new());
    assert_eq!(v.size_of(&mut ops), 0);
    assert_eq!(asked(), Vec::<usize>::new());
}

#[test]
fn spilled_vec_reports_what_the_ops_return_for_the_heap_pointer() {
    let mut v: SmallVec<Child, 2> = SmallVec::new();
    v.extend([Child(0), Child(0), Child(0)]);
    assert!(v.spilled());

    let mut ops = ops();
    assert_eq!(v.shallow_size_of(&mut ops), BLOCK);
    assert_eq!(asked(), [v.as_ptr().addr()]);
}

#[test]
fn deep_size_sums_the_children() {
    // inline: only the children count
    let v: SmallVec<Child, 4> = SmallVec::from([Child(10), Child(20), Child(30)]);
    let mut ops = ops();
    assert_eq!(v.size_of(&mut ops), 60);
    assert_eq!(asked(), Vec::<usize>::new());

    // spilled: the block plus the children
    let mut v: SmallVec<Child, 2> = SmallVec::new();
    v.extend([Child(10), Child(20), Child(30)]);
    let mut ops = self::ops();
    assert_eq!(v.size_of(&mut ops), BLOCK + 60);
    assert_eq!(asked().len(), 1);

    // empty
    let v: SmallVec<Child, 2> = SmallVec::new();
    let mut ops = self::ops();
    assert_eq!(v.size_of(&mut ops), 0);
}
