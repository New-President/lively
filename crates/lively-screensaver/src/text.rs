//! UTF-16 text in a fixed buffer.

/// Longer than any path Setup accepts.
const CAPACITY: usize = 1024;

/// Always followed by a zero. Text that does not fit becomes empty, so a cut-off path or
/// command can never be used.
#[derive(Clone)]
pub struct Text {
    units: [u16; CAPACITY],
    length: usize,
    overflowed: bool,
}

impl Default for Text {
    fn default() -> Self {
        Self {
            units: [0; CAPACITY],
            length: 0,
            overflowed: false,
        }
    }
}

impl Text {
    pub fn units(&self) -> &[u16] {
        self.units.get(..self.length).unwrap_or_default()
    }

    pub fn as_ptr(&self) -> *const u16 {
        self.units.as_ptr()
    }

    pub fn as_mut_ptr(&mut self) -> *mut u16 {
        self.units.as_mut_ptr()
    }

    fn push_unit(&mut self, unit: u16) {
        if self.length + 1 < CAPACITY
            && !self.overflowed
            && let Some(slot) = self.units.get_mut(self.length)
        {
            *slot = unit;
            self.length += 1;
        } else {
            self.units = [0; CAPACITY];
            self.length = 0;
            self.overflowed = true;
        }
    }

    /// ASCII only, which all of the stub's own text is.
    pub fn push(&mut self, ascii: &str) {
        for byte in ascii.bytes() {
            self.push_unit(u16::from(byte));
        }
    }

    pub fn push_units(&mut self, units: &[u16]) {
        for unit in units {
            self.push_unit(*unit);
        }
    }

    pub fn push_number(&mut self, number: u64) {
        let mut place = 10_000_000_000_000_000_000_u64;
        while place > 1 && number < place {
            place /= 10;
        }
        while place > 0 {
            self.push_unit(u16::from(b'0') + (number / place % 10) as u16);
            place /= 10;
        }
    }

    /// Let Windows write into the buffer. `fill` receives it with its capacity and returns the
    /// length without the zero, or `None` if it failed or did not fit.
    pub fn filled(fill: impl FnOnce(*mut u16, u32) -> Option<usize>) -> Option<Self> {
        let mut text = Self::default();
        let length = fill(text.units.as_mut_ptr(), CAPACITY as u32)?;
        if length == 0 || length >= CAPACITY {
            return None;
        }
        // The buffer behind the text may hold anything a failed or longer write left there.
        *text.units.get_mut(length)? = 0;
        text.length = length;
        Some(text)
    }

    /// A file of this directory.
    pub fn join(&self, file: &str) -> Self {
        let mut path = self.clone();
        if path.units().last() != Some(&u16::from(b'\\')) {
            path.push("\\");
        }
        path.push(file);
        path
    }

    /// The directory of this file path.
    pub fn parent(&self) -> Option<Self> {
        let end = self
            .units()
            .iter()
            .rposition(|unit| *unit == u16::from(b'\\'))?;
        let mut parent = Self::default();
        parent.push_units(self.units().get(..end)?);
        Some(parent)
    }

    /// A path with a drive or a share.
    pub fn is_absolute(&self) -> bool {
        let backslash = u16::from(b'\\');
        match self.units() {
            [drive, colon, slash, ..] if *colon == u16::from(b':') => {
                (*drive | 0x20).wrapping_sub(u16::from(b'a')) < 26 && *slash == backslash
            }
            [first, second, ..] => *first == backslash && *second == backslash,
            _ => false,
        }
    }
}

/// Equal to this ASCII text, ignoring case.
pub fn same(units: &[u16], ascii: &str) -> bool {
    units.len() == ascii.len()
        && units.iter().zip(ascii.bytes()).all(|(unit, byte)| {
            u8::try_from(*unit).is_ok_and(|unit| unit.eq_ignore_ascii_case(&byte))
        })
}

/// A plain decimal number.
pub fn number(units: &[u16]) -> Option<u64> {
    let mut number = 0_u64;
    for unit in units {
        let digit = unit.wrapping_sub(u16::from(b'0'));
        if digit > 9 {
            return None;
        }
        number = number.checked_mul(10)?.checked_add(u64::from(digit))?;
    }
    (!units.is_empty()).then_some(number)
}

#[cfg(test)]
impl std::fmt::Display for Text {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&String::from_utf16_lossy(self.units()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_survive_the_round_trip() {
        for value in [1, 9, 10, 1230, 4_294_967_296, i64::MAX as u64, u64::MAX] {
            let mut text = Text::default();
            text.push_number(value);
            assert_eq!(text.to_string(), value.to_string());
            assert_eq!(number(text.units()), Some(value));
        }
    }

    #[test]
    fn text_that_does_not_fit_is_dropped_whole() {
        let mut text = Text::default();
        text.push(&"x".repeat(CAPACITY - 1));
        assert_eq!(text.units().len(), CAPACITY - 1);
        text.push("y");
        text.push("z");
        assert!(text.units().is_empty());
        assert!(!text.is_absolute());
    }

    #[test]
    fn paths_are_joined_and_split() {
        let path = |from: &str| {
            let mut text = Text::default();
            text.push(from);
            text
        };
        assert_eq!(path(r"C:\a").join("b").to_string(), r"C:\a\b");
        assert_eq!(path(r"C:\").join("b").to_string(), r"C:\b");
        assert_eq!(path(r"C:\a\b.scr").parent().unwrap().to_string(), r"C:\a");
        assert!(path("b.scr").parent().is_none());
        for absolute in [r"C:\a", r"z:\", r"\\server\share"] {
            assert!(path(absolute).is_absolute(), "{absolute}");
        }
        for relative in ["", "a", r"a\b", r"\a", "C:a", r"1:\a"] {
            assert!(!path(relative).is_absolute(), "{relative}");
        }
    }
}
