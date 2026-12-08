use {
    serde_core::de::{
        Deserialize,
        DeserializeSeed,
        SeqAccess,
        value::{
            Error,
            SeqAccessDeserializer,
            U8Deserializer
        }
    },
    serde_test::{
        Token,
        assert_tokens
    },
    smallvec::SmallVec
};

#[test]
fn serde() {
    let mut small_vec: SmallVec<i32, 2> = SmallVec::new();
    assert_tokens(
        &small_vec,
        &[
            Token::Seq {
                len: Some(0)
            },
            Token::SeqEnd
        ]
    );
    small_vec.push(1);
    assert_tokens(
        &small_vec,
        &[
            Token::Seq {
                len: Some(1)
            },
            Token::I32(1),
            Token::SeqEnd
        ]
    );
    small_vec.extend([2, 3, 4]);
    assert_tokens(
        &small_vec,
        &[
            Token::Seq {
                len: Some(4)
            },
            Token::I32(1),
            Token::I32(2),
            Token::I32(3),
            Token::I32(4),
            Token::SeqEnd
        ]
    );
}

/// A sequence of exactly two elements (`1`, `2`) that reports `hint` as its
/// `size_hint`, whatever the truth is. `serde_test` cannot express this: its
/// length is tied to the token stream.
struct Hinted {
    hint: Option<usize>,
    yielded: u8
}

impl<'de> SeqAccess<'de> for Hinted {
    type Error = Error;

    fn next_element_seed<Seed: DeserializeSeed<'de>>(
        &mut self,
        seed: Seed
    ) -> Result<Option<Seed::Value>, Error> {
        if self.yielded == 2 {
            return Ok(None);
        }
        self.yielded += 1;
        seed.deserialize(U8Deserializer::new(self.yielded))
            .map(Some)
    }

    fn size_hint(&self) -> Option<usize> { self.hint }
}

fn deserialize_with_hint(hint: Option<usize>) -> Result<SmallVec<u8, 4>, Error> {
    SmallVec::deserialize(SeqAccessDeserializer::new(Hinted {
        hint,
        yielded: 0
    }))
}

#[test]
fn honest_size_hints_deserialize() {
    for hint in [None, Some(0), Some(2), Some(100)] {
        let vec = deserialize_with_hint(hint).unwrap();
        assert_eq!(vec.as_ref(), [1, 2], "hint {hint:?}");
    }
}

// FAILS on current main. `visit_seq` reserves whatever `size_hint` claims,
// uncapped. With `usize::MAX` a valid two-element sequence fails with a
// capacity overflow instead of deserializing.
//
// Expected fix: cap the reservation, as serde's own `Vec` impl does (about
// 1 MiB divided by `size_of::<Item>()`).
#[test]
fn size_hint_of_usize_max_is_not_trusted() {
    let vec = deserialize_with_hint(Some(usize::MAX))
        .expect("a valid two-element sequence must deserialize whatever its size_hint says");
    assert_eq!(vec.as_ref(), [1, 2]);
    assert!(
        vec.capacity() <= 1 << 20,
        "reserved {} bytes",
        vec.capacity()
    );
}

// FAILS on current main. A large hint that does not overflow makes the
// deserializer request a huge allocation: it either fails (an error for a
// valid input) or succeeds and reserves the whole range.
#[test]
fn huge_size_hint_is_not_reserved() {
    let vec = deserialize_with_hint(Some(1 << 40))
        .expect("a valid two-element sequence must deserialize whatever its size_hint says");
    assert_eq!(vec.as_ref(), [1, 2]);
    assert!(
        vec.capacity() <= 1 << 20,
        "reserved {} bytes",
        vec.capacity()
    );
}
