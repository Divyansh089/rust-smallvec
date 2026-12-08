use {
    super::SmallVec,
    alloc::alloc::Global,
    core::{
        alloc::Allocator,
        fmt::{
            Formatter,
            Result as Format
        },
        marker::PhantomData
    },
    serde_core::{
        de::{
            Deserialize,
            Deserializer,
            Error,
            SeqAccess,
            Visitor
        },
        ser::{
            Serialize,
            SerializeSeq,
            Serializer
        }
    }
};

const MAX_PREALLOC_BYTES: usize = 1024 * 1024;

impl<Item: Serialize, const INLINE: usize, Heap: Allocator> Serialize
    for SmallVec<Item, INLINE, Heap>
{
    #[inline]
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut state = serializer.serialize_seq(Some(self.len()))?;
        for item in self {
            state.serialize_element(item)?;
        }
        state.end()
    }
}

impl<'de, Item: Deserialize<'de>, const INLINE: usize> Deserialize<'de>
    for SmallVec<Item, INLINE, Global>
{
    #[inline]
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_seq(SmallVecVisitor {
            phantom: PhantomData
        })
    }
}

struct SmallVecVisitor<Item, const INLINE: usize> {
    phantom: PhantomData<Item>
}

impl<'de, Item: Deserialize<'de>, const INLINE: usize> Visitor<'de>
    for SmallVecVisitor<Item, INLINE>
{
    type Value = SmallVec<Item, INLINE, Global>;

    #[inline(always)]
    fn expecting(&self, formatter: &mut Formatter<'_>) -> Format {
        formatter.write_str("a sequence")
    }

    #[inline]
    fn visit_seq<B: SeqAccess<'de>>(self, mut seq: B) -> Result<Self::Value, B::Error> {
        // hint comes from input, so is untrusted, cap it.
        let length = match size_of::<Item>() {
            0 => 0,
            size => seq.size_hint().unwrap_or(0).min(MAX_PREALLOC_BYTES / size)
        };

        let mut values = SmallVec::new();
        values.try_reserve(length).map_err(B::Error::custom)?;

        while let Some(value) = seq.next_element()? {
            values.push(value);
        }

        Ok(values)
    }
}
