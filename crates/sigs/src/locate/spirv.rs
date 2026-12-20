//! Struct layouts from SPIR-V modules.
//!
//! Linux 2.0.101989 precompiles GPUI's shaders to SPIR-V with their names
//! stripped, but each struct member keeps its `Offset` decoration.

use std::collections::HashMap;

use sunrise_hook::image::Image;

const MAGIC: [u8; 4] = [0x03, 0x02, 0x23, 0x07];
/// Real shader modules are tens of KB.
const LARGEST: usize = 0x10_0000;
/// Magic, version, generator, id bound and schema.
const HEADER: usize = 5;
const MEMBER_DECORATE: u32 = 72;
const OFFSET: u32 = 35;

/// Whether some SPIR-V module in `image` has a struct whose members sit at
/// exactly `offsets`, in order.
pub fn reflects(image: &Image<'_>, offsets: &[u32]) -> bool {
   image
      .find_data(&MAGIC)
      .into_iter()
      .filter(|at| at % 4 == 0)
      .any(|at| {
         let word = |n: usize| {
            image
               .read(at + 4 * n, 4)
               .and_then(|bytes| Some(u32::from_le_bytes(bytes.try_into().ok()?)))
         };
         // Each struct's members, `member -> offset`.
         let mut structs = HashMap::<u32, HashMap<u32, u32>>::new();
         let mut n = HEADER;
         while 4 * n < LARGEST
            && let Some(head) = word(n)
         {
            let count = usize::try_from(head >> 16).unwrap_or(0);
            if count == 0 {
               break;
            }
            if head & 0xFFFF == MEMBER_DECORATE
               && count == 5
               && word(n + 3) == Some(OFFSET)
               && let (Some(id), Some(member), Some(offset)) =
                  (word(n + 1), word(n + 2), word(n + 4))
            {
               structs.entry(id).or_default().insert(member, offset);
            }
            n += count;
         }
         structs.values().any(|members| {
            members.len() == offsets.len()
               && (0..).zip(offsets).all(|(member, offset)| members.get(&member) == Some(offset))
         })
      })
}
