use {
    arbitrary::{
        Arbitrary,
        Unstructured
    },
    smallvec::SmallVec
};

// `Vec<u8>` is the oracle: smallvec's impl is meant to behave exactly like it.

const BYTES: [u8; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

/// Plenty of "yes, another item" bytes, so that the vec is longer than the
/// inline capacity used below.
const LONG: [u8; 64] = [0xFF; 64];

#[test]
fn deterministic_for_fixed_bytes() {
    let first = SmallVec::<u8, 4>::arbitrary(&mut Unstructured::new(&BYTES)).unwrap();
    let second = SmallVec::<u8, 4>::arbitrary(&mut Unstructured::new(&BYTES)).unwrap();
    assert_eq!(first, second);
}

#[test]
fn matches_vec() {
    for bytes in [&BYTES[..], &LONG[..], &[][..], &[1][..]] {
        let small = SmallVec::<u8, 4>::arbitrary(&mut Unstructured::new(bytes)).unwrap();
        let vec = Vec::<u8>::arbitrary(&mut Unstructured::new(bytes)).unwrap();
        assert_eq!(small, vec, "{} bytes", bytes.len());
    }
}

#[test]
fn take_rest_matches_vec() {
    for bytes in [&BYTES[..], &LONG[..], &[][..]] {
        let small = SmallVec::<u8, 4>::arbitrary_take_rest(Unstructured::new(bytes)).unwrap();
        let vec = Vec::<u8>::arbitrary_take_rest(Unstructured::new(bytes)).unwrap();
        assert_eq!(small, vec, "{} bytes", bytes.len());
    }
}

#[test]
fn long_input_spills() {
    let small = SmallVec::<u8, 4>::arbitrary(&mut Unstructured::new(&LONG)).unwrap();
    assert!(
        small.len() > 4,
        "the input is meant to be long enough to spill"
    );
    assert!(small.spilled());

    let small = SmallVec::<u8, 4>::arbitrary_take_rest(Unstructured::new(&LONG)).unwrap();
    assert!(small.spilled());

    // and a short one does not
    let small = SmallVec::<u8, 64>::arbitrary(&mut Unstructured::new(&BYTES)).unwrap();
    assert!(!small.spilled());
}
