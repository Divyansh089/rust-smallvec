use {
    super::SmallVec,
    alloc::{
        alloc::{
            Allocator,
            Global
        },
        collections::BTreeMap as Map,
        format
    },
    borsh::{
        BorshDeserialize,
        BorshSchema,
        BorshSerialize,
        io::{
            Error,
            ErrorKind,
            Read,
            Result as Serial,
            Write
        },
        schema::{
            Declaration,
            Definition
        }
    },
    core::iter::repeat_with
};

impl<Item: BorshSerialize, const INLINE: usize, Heap: Allocator> BorshSerialize
    for SmallVec<Item, INLINE, Heap>
{
    #[inline]
    fn serialize<Writer: Write>(&self, writer: &mut Writer) -> Serial<()> {
        TryInto::<u32>::try_into(self.len())
            .map_err(|_| {
                Error::new(
                    ErrorKind::InvalidInput,
                    "Input SmallVec exceeds maximum length of u32::MAX"
                )
            })
            .map(|length| {
                length.serialize(writer)?;
                for element in self {
                    element.serialize(writer)?;
                }
                Ok(())
            })
            .flatten()
    }
}

impl<Item: BorshDeserialize, const INLINE: usize> BorshDeserialize
    for SmallVec<Item, INLINE, Global>
{
    #[inline]
    fn deserialize_reader<Reader: Read>(reader: &mut Reader) -> Serial<Self> {
        let length = u32::deserialize_reader(reader)?;
        repeat_with(|| Item::deserialize_reader(reader))
            .take(length.try_into().map_err(|_| Error::new(
                ErrorKind::OutOfMemory,
                "Cannot deserialize a sequence with more than usize::MAX elements in this machine"
            ))?)
            .collect()
    }
}

impl<Item: BorshSchema, const INLINE: usize, Heap: Allocator> BorshSchema
    for SmallVec<Item, INLINE, Heap>
{
    #[inline(always)]
    fn declaration() -> Declaration { format!("Vec<{}>", Item::declaration()) }

    #[inline]
    fn add_definitions_recursively(definitions: &mut Map<Declaration, Definition>) {
        let declaration = Self::declaration();
        if definitions.contains_key(&declaration) {
            return;
        }
        Item::add_definitions_recursively(definitions);
        definitions.insert(
            declaration,
            Definition::Sequence {
                length_width: 4,
                length_range: 0..=u32::MAX as u64,
                elements: Item::declaration()
            }
        );
    }
}
