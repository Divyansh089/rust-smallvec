//! The `proptest` strategy (smallvec#943).
use {
    proptest::{
        arbitrary::Arbitrary,
        strategy::{
            Strategy,
            ValueTree
        },
        test_runner::TestRunner
    },
    smallvec::SmallVec
};

#[test]
fn strategy_respects_the_size_range_and_covers_inline_and_spilled() {
    // INLINE = 4, lengths 2..10: both shapes are possible
    let strategy = <SmallVec<u8, 4>>::arbitrary_with((2..10).into());
    let mut runner = TestRunner::deterministic();

    let (mut inline, mut spilled) = (0, 0);
    for _ in 0..300 {
        let v = strategy.new_tree(&mut runner).unwrap().current();
        assert!(
            (2..10).contains(&v.len()),
            "length {} is out of range",
            v.len()
        );
        if v.spilled() {
            spilled += 1;
        } else {
            inline += 1;
        }
    }
    assert!(inline > 0, "never produced an inline vec");
    assert!(spilled > 0, "never produced a spilled vec");
}

#[test]
fn strategy_shrinks_within_the_range() {
    let strategy = <SmallVec<u8, 4>>::arbitrary_with((3..10).into());
    let mut runner = TestRunner::deterministic();
    let mut tree = strategy.new_tree(&mut runner).unwrap();
    while tree.simplify() {
        assert!(tree.current().len() >= 3);
    }
    assert_eq!(tree.current().len(), 3);
}

#[test]
fn default_parameters_work() {
    let strategy = proptest::arbitrary::any::<SmallVec<u8, 4>>();
    let mut runner = TestRunner::deterministic();
    for _ in 0..50 {
        let v = strategy.new_tree(&mut runner).unwrap().current();
        assert_eq!(v.iter().copied().collect::<Vec<_>>(), v.to_vec());
    }
}
