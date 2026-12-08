//! RIFF chunks: a 4-byte tag, a little-endian u32 size and the body,
//! padded to an even length.

/// One chunk of a list.
#[derive(Clone, Copy, Debug)]
pub struct Chunk<'a> {
    pub tag: [u8; 4],
    pub body: &'a [u8],
}

/// The chunks of `bytes`, in order. Stops at the first header that does
/// not fit; a body longer than what remains yields `Err(tag)` and ends the
/// list, so the caller can tell a lying size from a short list.
pub fn chunks(bytes: &[u8]) -> impl Iterator<Item = Result<Chunk<'_>, [u8; 4]>> + '_ {
    let mut pos = 0usize;
    std::iter::from_fn(move || {
        let header = bytes.get(pos..pos.checked_add(8)?)?;
        let mut tag = [0u8; 4];
        tag.copy_from_slice(header.get(..4)?);
        let size = u32::from_le_bytes(header.get(4..8)?.try_into().ok()?) as usize;
        let start = pos + 8;
        let Some(body) = start
            .checked_add(size)
            .and_then(|end| bytes.get(start..end))
        else {
            pos = bytes.len();
            return Some(Err(tag));
        };
        pos = start + size + (size & 1);
        Some(Ok(Chunk { tag, body }))
    })
}

/// A `LIST` chunk's type and contents.
pub fn list<'a>(chunk: &Chunk<'a>) -> Option<([u8; 4], &'a [u8])> {
    if &chunk.tag != b"LIST" {
        return None;
    }
    let kind: [u8; 4] = chunk.body.get(..4)?.try_into().ok()?;
    Some((kind, chunk.body.get(4..)?))
}

pub fn u16_at(b: &[u8], at: usize) -> u16 {
    b.get(at..at + 2)
        .and_then(|s| s.try_into().ok())
        .map_or(0, u16::from_le_bytes)
}

pub fn u32_at(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 4)
        .and_then(|s| s.try_into().ok())
        .map_or(0, u32::from_le_bytes)
}

/// A NUL-terminated (or full-width) Latin-1 name.
pub fn name_at(b: &[u8], at: usize, width: usize) -> String {
    let raw = b.get(at..at + width).unwrap_or(&[]);
    let end = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
    raw.iter()
        .take(end)
        .map(|&c| char::from(c))
        .collect::<String>()
        .trim_end()
        .to_string()
}
