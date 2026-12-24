//! Not in the original crate: the words of a dictionary as one compact graph.
//!
//! The original tries carry a frequency for every word, which the segmenter never reads. This
//! form has the same words without it and shares equal endings. It is read in place, like the
//! tries. `examples/pack_words.rs` writes it and explains the layout.

use icu_provider::prelude::*;

/// The words of a dictionary.
#[derive(Debug, PartialEq, Clone, Copy, yoke::Yokeable, zerofrom::ZeroFrom)]
#[cfg_attr(feature = "datagen", derive(serde::Serialize, databake::Bake))]
#[cfg_attr(feature = "datagen", databake(path = icu_segmenter::provider))]
#[cfg_attr(feature = "serde", derive(serde::Deserialize))]
pub struct Words<'data> {
    #[cfg_attr(feature = "serde", serde(borrow))]
    data: &'data [u8],
}

/// Characters with the same upper byte: how many are in the pages before, and which these are.
const PAGE: usize = 2 + 32;
/// The bytes of the largest number, a position in the nodes.
const PLACE: usize = 3;
const NOWHERE: usize = 0xff_ffff;
/// A node that only says where the real one is.
const ELSEWHERE: u8 = 0x80;
const ENDS_WORD: u8 = 0x40;
/// A character that is a word and starts no other.
const ONLY_WORD: u8 = ELSEWHERE | ENDS_WORD;

impl<'data> Words<'data> {
    /// The data must come from `examples/pack_words.rs`.
    pub const fn new(data: &'data [u8]) -> Self {
        Self { data }
    }

    /// Starts at the beginning of a word.
    pub fn cursor(self) -> WordsCursor<'data> {
        let count = |i: usize| self.data[i] as usize | (self.data[i + 1] as usize) << 8;
        let (index, rest) = self.data[6..].split_at(256);
        let (pages, rest) = rest.split_at(count(0) * PAGE);
        let (ranks, rest) = rest.split_at(count(2) * 2);
        let (starts, rest) = rest.split_at(count(2) * PLACE);
        let (shared, nodes) = rest.split_at(count(4) * PLACE);
        WordsCursor {
            index,
            pages,
            ranks,
            starts,
            shared,
            nodes,
            at: At::Start,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum At {
    Start,
    Node(usize),
    /// After a word that no longer word continues.
    End,
    Nowhere,
}

/// The characters of a word so far. Two are equal if the same can follow.
#[derive(Debug, Clone, PartialEq)]
pub struct WordsCursor<'a> {
    index: &'a [u8],
    pages: &'a [u8],
    ranks: &'a [u8],
    starts: &'a [u8],
    shared: &'a [u8],
    nodes: &'a [u8],
    at: At,
}

impl WordsCursor<'_> {
    /// Goes on by a character.
    pub fn step32(&mut self, c: u32) {
        if let Ok(unit) = u16::try_from(c) {
            self.step16(unit);
        } else {
            self.step16(((c >> 10) + 0xd7c0) as u16);
            self.step16((c & 0x3ff | 0xdc00) as u16);
        }
    }

    /// Whether the steps so far make a word.
    pub fn is_word(&self) -> bool {
        match self.at {
            At::Node(at) => self.nodes[at] >= ELSEWHERE && self.nodes[at] & ENDS_WORD != 0,
            At::End => true,
            At::Start | At::Nowhere => false,
        }
    }

    /// Whether no word continues from here.
    pub fn is_empty(&self) -> bool {
        matches!(self.at, At::End | At::Nowhere)
    }

    fn step16(&mut self, unit: u16) {
        self.at = match (self.at, self.character(unit)) {
            (At::Start, Some(character)) => match place(self.starts, character) {
                NOWHERE => At::Nowhere,
                start => self.node(start),
            },
            (At::Node(at), Some(character)) => {
                let rank = self.ranks[character * 2] as usize
                    | (self.ranks[character * 2 + 1] as usize) << 8;
                self.follow(at, rank)
            }
            _ => At::Nowhere,
        };
    }

    /// The place of this character among all that the dictionary has.
    fn character(&self, unit: u16) -> Option<usize> {
        let page = self.index[usize::from(unit >> 8)] as usize * PAGE;
        let page = self.pages.get(page..page + PAGE)?;
        let (byte, bit) = (usize::from(unit & 0xff) / 8, unit % 8);
        let (before, bits) = page.split_at(2);
        if bits[byte] >> bit & 1 == 0 {
            return None;
        }
        let same_byte = (bits[byte] & ((1 << bit) - 1)).count_ones();
        let count = bits[..byte].iter().map(|b| b.count_ones()).sum::<u32>() + same_byte;
        Some((before[0] as usize | (before[1] as usize) << 8) + count as usize)
    }

    fn follow(&self, node: usize, rank: usize) -> At {
        let mut at = node;
        let head = self.nodes[at];
        at += 1;
        if head < ELSEWHERE {
            return if head as usize == rank {
                self.node(at)
            } else {
                At::Nowhere
            };
        }
        let mut count = |bits: u8| match bits & 7 {
            7 => 7 + self.number(&mut at),
            few => few as usize,
        };
        let (last, inner) = (count(head >> 3), count(head));
        // Words that end with this character, in ascending order.
        let mut next = 0;
        for _ in 0..last {
            next += self.number(&mut at);
            if next == rank {
                return At::End;
            }
            next += 1;
        }
        if inner == 0 {
            return At::Nowhere;
        }
        // The first way on needs no pointer: it is behind this node.
        let first = self.number(&mut at) == rank;
        let mut chosen = None;
        next = 0;
        for i in 1..inner {
            next += self.number(&mut at);
            if next == rank {
                chosen = Some(i);
            }
            next += 1;
        }
        if !first && chosen.is_none() {
            return At::Nowhere;
        }
        let mut pointer = 0;
        for i in 1..inner {
            let number = self.number(&mut at);
            if chosen == Some(i) {
                pointer = number;
            }
        }
        if first {
            self.node(at)
        } else {
            self.node(self.target(at, pointer))
        }
    }

    fn node(&self, at: usize) -> At {
        match self.nodes[at] {
            ELSEWHERE => {}
            ONLY_WORD => return At::End,
            _ => return At::Node(at),
        }
        let mut at = at + 1;
        let pointer = self.number(&mut at);
        At::Node(self.target(at, pointer))
    }

    /// Odd pointers go through the table of often shared nodes, even ones count from `at`.
    fn target(&self, at: usize, pointer: usize) -> usize {
        if pointer & 1 == 1 {
            place(self.shared, pointer >> 1)
        } else {
            at + (pointer >> 1)
        }
    }

    /// Seven bits per byte, the highest first; all but the last byte have the top bit.
    fn number(&self, at: &mut usize) -> usize {
        let mut number = 0;
        loop {
            let byte = self.nodes[*at];
            *at += 1;
            number = number << 7 | (byte & 0x7f) as usize;
            if byte < 0x80 {
                return number;
            }
        }
    }
}

fn place(table: &[u8], i: usize) -> usize {
    let bytes = &table[i * PLACE..][..PLACE];
    bytes[0] as usize | (bytes[1] as usize) << 8 | (bytes[2] as usize) << 16
}
