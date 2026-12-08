// Adopted from `tests/test_buf_mut.rs` in the `bytes` crate.

use {
    bytes::{
        Buf as _,
        BufMut as _
    },
    std::panic::{
        AssertUnwindSafe,
        catch_unwind
    }
};

type SmallVec = smallvec::SmallVec<u8, 8>;

#[test]
fn smallvec_as_mut_buf() {
    let mut buf = SmallVec::with_capacity(64);

    assert_eq!(buf.remaining_mut(), isize::MAX as usize);

    assert!(buf.chunk_mut().len() >= 64);

    buf.put(&b"zomg"[..]);

    assert_eq!(&buf, b"zomg");

    assert_eq!(buf.remaining_mut(), isize::MAX as usize - 4);
    assert_eq!(buf.capacity(), 64);

    for _ in 0..16 {
        buf.put(&b"zomg"[..]);
    }

    assert_eq!(buf.len(), 68);
}

#[test]
fn smallvec_put_bytes() {
    let mut buf = SmallVec::new();
    buf.push(17);
    buf.put_bytes(19, 2);
    assert_eq!([17, 19, 19], &buf[..]);
}

// `put_u8`, `put_u16`, `put_int` and friends are `bytes`' own default methods
// on top of `put_slice`; one test is enough to show they work through
// smallvec, including the panics they raise themselves.
#[test]
fn default_methods_go_through_put_slice() {
    let mut buf = SmallVec::with_capacity(8);
    buf.put_u8(33);
    assert_eq!(b"\x21", &buf[..]);

    buf.clear();
    buf.put_u16(8532);
    assert_eq!(b"\x21\x54", &buf[..]);
    buf.clear();
    buf.put_u16_le(8532);
    assert_eq!(b"\x54\x21", &buf[..]);

    buf.clear();
    buf.put_int(0x1020304050607080, 3);
    assert_eq!(b"\x60\x70\x80", &buf[..]);
    buf.clear();
    buf.put_int_le(0x1020304050607080, 3);
    assert_eq!(b"\x80\x70\x60", &buf[..]);

    for oversized in [
        catch_unwind(AssertUnwindSafe(|| {
            SmallVec::with_capacity(8).put_int(1, 9)
        })),
        catch_unwind(AssertUnwindSafe(|| {
            SmallVec::with_capacity(8).put_int_le(1, 9)
        }))
    ] {
        assert!(oversized.is_err());
    }
}

#[test]
#[should_panic(expected = "advance out of bounds")]
fn smallvec_advance_mut() {
    let mut buf = SmallVec::with_capacity(8);
    unsafe {
        buf.advance_mut(12);
    }
}

#[test]
fn advance_mut_success_path() {
    let mut buf = SmallVec::with_capacity(8);
    buf.put_slice(b"ab");

    let chunk = buf.chunk_mut();
    assert!(chunk.len() >= 3);
    chunk[0..3].copy_from_slice(b"cde");
    // SAFETY: the first three bytes of the chunk were just written.
    unsafe { buf.advance_mut(3) };

    assert_eq!(&buf[..], b"abcde");
    assert_eq!(buf.remaining_mut(), isize::MAX as usize - 5);
}

#[test]
fn advance_mut_up_to_the_capacity() {
    let mut buf = SmallVec::new();
    let capacity = buf.capacity();
    let chunk = buf.chunk_mut();
    assert_eq!(chunk.len(), capacity);
    chunk.copy_from_slice(&vec![7u8; capacity]);
    // SAFETY: every byte of the chunk was written.
    unsafe { buf.advance_mut(capacity) };
    assert_eq!(buf.len(), capacity);
    assert!(buf.iter().all(|&byte| byte == 7));
}

#[test]
fn chunk_mut_grows_a_full_vec() {
    let mut buf = SmallVec::new();
    buf.put_slice(&[1u8; 8]);
    assert_eq!(buf.len(), buf.capacity());
    assert!(!buf.spilled());

    // Full: `chunk_mut` reserves 64 more bytes before handing out a chunk.
    let chunk_len = buf.chunk_mut().len();
    assert!(chunk_len >= 64, "got {chunk_len}");
    assert!(buf.spilled());
    assert_eq!(buf.len(), 8, "growing must not change the length");
    assert_eq!(&buf[..], &[1u8; 8]);
}

#[test]
fn put_a_non_contiguous_buf_across_the_spill_boundary() {
    let mut buf = SmallVec::new();
    buf.put_slice(b"abcdef");
    assert!(!buf.spilled());

    // Two chunks of three bytes: the first fits inline, the vec spills in
    // the middle of the copy.
    let source = (&b"ghi"[..]).chain(&b"jkl"[..]);
    assert_eq!(source.chunk(), b"ghi");
    buf.put(source);

    assert!(buf.spilled());
    assert_eq!(&buf[..], b"abcdefghijkl");
}

#[test]
fn put_bytes_panics_instead_of_wrapping() {
    let mut buf = SmallVec::new();
    buf.put_slice(b"ab");
    let result = catch_unwind(AssertUnwindSafe(|| buf.put_bytes(0, usize::MAX)));
    assert!(result.is_err());
    // The items that fit before the capacity overflow may have been written,
    // but nothing already in the vec is lost.
    assert_eq!(&buf[..2], b"ab");
    assert!(buf[2..].iter().all(|&byte| byte == 0));
}
