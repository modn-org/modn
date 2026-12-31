const HEADER: usize = 72;
const EXPORTS: usize = 0;
const THREAD_CALLBACKS: usize = 9;
const DOTNET: usize = 14;
const IL_ONLY: u32 = 0x1;
const NATIVE_ENTRY_POINT: u32 = 0x10;
const PAGE: u32 = 0x1000;
const SECTOR: usize = 0x200;

pub(super) struct Image<'a> {
    bytes: &'a [u8],
    entry_point: u32,
    directories: usize,
    directory_count: usize,
    sections: &'a [u8],
}

impl<'a> Image<'a> {
    pub(super) fn parse(bytes: &'a [u8]) -> Option<Self> {
        let signature = size(long(bytes, 0x3c)?)?;
        if slice(bytes, 0, 2)? != b"MZ" || slice(bytes, signature, 4)? != b"PE\0\0" {
            return None;
        }
        let optional = signature + 24;
        let directories = optional
            + match word(bytes, optional)? {
                0x10b => 96,
                0x20b => 112,
                _ => return None,
            };
        if long(bytes, optional + 32)? < PAGE {
            return None;
        }
        let table = optional + usize::from(word(bytes, signature + 20)?);
        let count = usize::from(word(bytes, signature + 6)?);
        Some(Self {
            bytes,
            entry_point: long(bytes, optional + 16)?,
            directories,
            directory_count: size(long(bytes, directories - 4)?)?,
            sections: slice(bytes, table, count * 40)?,
        })
    }

    pub(super) fn is_only_dotnet(&self) -> bool {
        self.dotnet_code_only().unwrap_or(false)
    }

    fn dotnet_code_only(&self) -> Option<bool> {
        let (address, length) = self.directory(DOTNET)?;
        if address == 0 || size(length)? < HEADER {
            return None;
        }
        let header = self.loaded(address, HEADER)?;
        let flags = long(header, 16)?;
        let starts_native =
            self.entry_point != 0 && self.loaded(self.entry_point, 2)? != b"\xff\x25";
        Some(
            size(long(header, 0)?)? >= HEADER
                && flags & (IL_ONLY | NATIVE_ENTRY_POINT) == IL_ONLY
                && self.loaded(long(header, 8)?, 4)? == b"BSJB"
                && slice(header, 64, 8)? == [0; 8]
                && self.directory(EXPORTS)? == (0, 0)
                && self.directory(THREAD_CALLBACKS)? == (0, 0)
                && !starts_native,
        )
    }

    fn directory(&self, index: usize) -> Option<(u32, u32)> {
        if index >= self.directory_count {
            return Some((0, 0));
        }
        let at = self.directories + index * 8;
        Some((long(self.bytes, at)?, long(self.bytes, at + 4)?))
    }

    fn loaded(&self, address: u32, length: usize) -> Option<&'a [u8]> {
        self.sections
            .as_chunks::<40>()
            .0
            .iter()
            .find_map(|section| {
                let offset = size(address.checked_sub(long(section, 12)?)?)?;
                let stored = size(long(section, 16)?)?;
                let start = size(long(section, 20)?)?;
                if start % SECTOR != 0 || offset.checked_add(length)? > stored {
                    return None;
                }
                slice(self.bytes, start.checked_add(offset)?, length)
            })
    }
}

fn slice(bytes: &[u8], start: usize, length: usize) -> Option<&[u8]> {
    bytes.get(start..start.checked_add(length)?)
}

fn word(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(slice(bytes, at, 2)?.try_into().ok()?))
}

fn long(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(slice(bytes, at, 4)?.try_into().ok()?))
}

fn size(value: u32) -> Option<usize> {
    usize::try_from(value).ok()
}
