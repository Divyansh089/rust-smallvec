#![cfg(not(miri))]

use {
    rayon::{
        iter::ParallelIterator,
        prelude::ParallelSlice
    },
    smallvec::SmallVec,
    std::sync::{
        Arc,
        atomic::{
            AtomicUsize,
            Ordering
        }
    }
};

/// Counts its drops in a shared counter; `Send`, unlike the shared `Tracked`.
struct Counted {
    id: usize,
    drops: Arc<AtomicUsize>
}

impl Drop for Counted {
    fn drop(&mut self) { self.drops.fetch_add(1, Ordering::SeqCst); }
}

fn counted<const N: usize>(count: usize, drops: &Arc<AtomicUsize>) -> SmallVec<Counted, N> {
    (0..count)
        .map(|id| Counted {
            id,
            drops: drops.clone()
        })
        .collect()
}

#[test]
fn rayon() {
    assert_eq!(
        [0, 1, 2, 3]
            .par_chunks(2)
            .map(SmallVec::<i32, 2>::from)
            .flatten()
            .collect::<Vec<i32>>(),
        [0, 1, 2, 3]
    );
}

#[test]
fn spilled_vec_is_a_parallel_iterator() {
    let v: SmallVec<i32, 2> = (0..1000).collect();
    assert!(v.spilled());
    let sum: i32 = v.map(|item| item * 2).sum();
    assert_eq!(sum, (0..1000).map(|item| item * 2).sum::<i32>());

    let v: SmallVec<i32, 2> = (0..1000).collect();
    let collected: Vec<i32> = v.map(|item| item + 1).collect();
    assert_eq!(collected, (1..=1000).collect::<Vec<_>>());
}

#[test]
fn every_item_is_dropped_once_when_fully_consumed() {
    for (count, spilled) in [(2, false), (500, true)] {
        let drops = Arc::new(AtomicUsize::new(0));
        let v: SmallVec<Counted, 4> = counted(count, &drops);
        assert_eq!(v.spilled(), spilled);

        let total = v.map(|item| item.id).sum::<usize>();
        assert_eq!(total, (0..count).sum::<usize>());
        assert_eq!(drops.load(Ordering::SeqCst), count);
    }
}

// `any` and `find_any` stop early: the producer must still drop the items
// nobody asked for, exactly once.
#[test]
fn early_exit_drops_the_rest_exactly_once() {
    for count in [3, 1000] {
        let drops = Arc::new(AtomicUsize::new(0));
        let v: SmallVec<Counted, 2> = counted(count, &drops);
        assert!(v.any(|item| item.id == 1));
        assert_eq!(drops.load(Ordering::SeqCst), count, "any, {count} items");

        let drops = Arc::new(AtomicUsize::new(0));
        let v: SmallVec<Counted, 2> = counted(count, &drops);
        let found = v.find_any(|item| item.id == 2);
        assert_eq!(found.as_ref().map(|item| item.id), Some(2));
        drop(found);
        assert_eq!(
            drops.load(Ordering::SeqCst),
            count,
            "find_any, {count} items"
        );
    }
}

#[test]
fn an_unconsumed_vec_still_drops_normally() {
    let drops = Arc::new(AtomicUsize::new(0));
    let v: SmallVec<Counted, 2> = counted(10, &drops);
    drop(v);
    assert_eq!(drops.load(Ordering::SeqCst), 10);
}
