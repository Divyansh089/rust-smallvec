use {
    borsh::{
        BorshDeserialize,
        BorshSchema,
        io::ErrorKind,
        to_vec
    },
    smallvec::SmallVec,
    std::collections::BTreeMap
};

#[test]
fn round_trip() {
    let smallvec = SmallVec::<u8, 6>::from([1, 2, 3]);
    let bytes = to_vec(&smallvec).unwrap();
    let new = SmallVec::<u8, 6>::deserialize(&mut bytes.as_ref()).unwrap();
    assert_eq!(new, smallvec);
}

#[test]
fn round_trip_zst() {
    let smallvec = SmallVec::<(), 5>::from([(); 0x100]);
    let bytes = to_vec(&smallvec).unwrap();
    let new = SmallVec::<(), 100>::deserialize(&mut bytes.as_ref()).unwrap();
    assert_eq!(new, smallvec);
}

// The length prefix is a `u32`. A ZST vec can be longer than that without
// allocating anything, so the error path is testable on 64-bit targets.
#[cfg(target_pointer_width = "64")]
#[test]
fn serializing_more_than_u32_max_items_is_an_invalid_input_error() {
    let mut v: SmallVec<(), 2> = SmallVec::new();
    // SAFETY: ZSTs need no storage and `()` has no invariants.
    unsafe { v.set_len(u32::MAX as usize + 1) };

    let mut bytes = Vec::new();
    let error = borsh::BorshSerialize::serialize(&v, &mut bytes).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidInput);
    assert!(bytes.is_empty(), "nothing is written before the check");

    // SAFETY: as above.
    unsafe { v.set_len(0) };
}

#[test]
fn schema_matches_vec() {
    assert_eq!(
        <SmallVec<u32, 4> as BorshSchema>::declaration(),
        <Vec<u32> as BorshSchema>::declaration()
    );

    let mut small = BTreeMap::new();
    <SmallVec<u32, 4> as BorshSchema>::add_definitions_recursively(&mut small);
    let mut vec = BTreeMap::new();
    <Vec<u32> as BorshSchema>::add_definitions_recursively(&mut vec);
    assert_eq!(small, vec);

    // nested
    let mut small = BTreeMap::new();
    <SmallVec<SmallVec<u8, 2>, 4> as BorshSchema>::add_definitions_recursively(&mut small);
    let mut vec = BTreeMap::new();
    <Vec<Vec<u8>> as BorshSchema>::add_definitions_recursively(&mut vec);
    assert_eq!(small, vec);
}
