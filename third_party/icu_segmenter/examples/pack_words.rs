//! Writes `data/*.words` from the dictionaries of `icu_segmenter_data`, and checks that every
//! file has exactly the words of the original. Run it after an update of the crates:
//!
//! `cargo run --release --example pack_words` in the folder of this crate.
//!
//! A file has, with the lowest byte of each number first:
//! - 3 numbers of 2 bytes: how many pages, characters and shared nodes follow
//! - 256 bytes: the page of the characters with this upper byte, or 255
//! - the pages: 2 bytes for the number of characters before it, and a bit for each of its 256
//! - 2 bytes per character: its rank, 0 for the most frequent
//! - 3 bytes per character: the node after it at the start of a word, or 0xffffff
//! - 3 bytes per shared node: where it is
//! - the nodes
//!
//! A node is one of
//! - a byte below 0x80: the only way on is the character with this rank, to the node behind
//! - 0x80 and a pointer: the node is there
//! - 0x80, plus 0x40 if a word ends here, plus 8 times the number of ways on that end a word
//!   and lead no further, plus the number of the others. 7 stands for 7 and more; then the
//!   number less 7 follows. The ranks of the first kind; the rank of the first of the second
//!   kind, whose node is behind this one; the ranks of the others, and a pointer for each.
//!
//! Ranks are ascending and less one more than the one before. Such numbers and pointers have
//! 7 bits in a byte, the highest first, and 0x80 on all bytes but the last. An even pointer is
//! twice the way from the end of this node, an odd one twice the place in the shared nodes + 1.
use icu_provider::prelude::*;
use icu_segmenter::provider::*;
use std::collections::{BTreeSet, HashMap};

type State = usize;

/// The smallest automaton for some words. State 0 ends a word and leads nowhere.
struct Automaton {
    /// Whether a word ends here, and the ways on.
    states: Vec<(bool, Vec<(u16, State)>)>,
    start: State,
}

impl Automaton {
    fn new(words: &BTreeSet<Vec<u16>>) -> Self {
        let mut states = Vec::new();
        let mut known = HashMap::new();
        let mut keep = |state: (bool, Vec<(u16, State)>)| {
            *known.entry(state.clone()).or_insert_with(|| {
                states.push(state);
                states.len() - 1
            })
        };
        assert_eq!(keep((true, vec![])), 0);
        let mut open = vec![(false, vec![])];
        let mut last: &[u16] = &[];
        for word in words.iter().map(Vec::as_slice).chain([[].as_slice()]) {
            let same = last.iter().zip(word).take_while(|(a, b)| a == b).count();
            while open.len() > same + 1 {
                let state = keep(open.pop().unwrap());
                let unit = last[open.len() - 1];
                open.last_mut().unwrap().1.push((unit, state));
            }
            open.resize(word.len() + 1, (false, vec![]));
            open.last_mut().unwrap().0 = !word.is_empty();
            last = word;
        }
        let start = keep(open.pop().unwrap());
        Self { states, start }
    }
}

fn number(mut n: usize) -> Vec<u8> {
    let mut bytes = vec![(n & 127) as u8];
    while n > 127 {
        n >>= 7;
        bytes.push((n & 127) as u8 | 128);
    }
    bytes.reverse();
    bytes
}

fn ranks(ranks: impl Iterator<Item = usize>) -> Vec<u8> {
    let mut next = 0;
    ranks
        .flat_map(|rank| {
            let bytes = number(rank - next);
            next = rank + 1;
            bytes
        })
        .collect()
}

struct Writer<'a> {
    states: &'a [(bool, Vec<(u16, State)>)],
    ranks: HashMap<u16, usize>,
    shared: HashMap<State, usize>,
    /// Backwards, so that the way to every node is known when it is needed.
    out: Vec<u8>,
    /// The length of `out` after a node was written.
    at: HashMap<State, usize>,
    weights: HashMap<State, usize>,
    /// How many bytes a place in the shared nodes would save.
    far: HashMap<State, usize>,
}

impl Writer<'_> {
    fn weight(&mut self, state: State) -> usize {
        if let Some(weight) = self.weights.get(&state) {
            return *weight;
        }
        let states = self.states;
        let ways = states[state].1.iter();
        let weight = 1 + ways
            .map(|(_, to)| 2 + if *to == 0 { 0 } else { self.weight(*to) })
            .sum::<usize>();
        self.weights.insert(state, weight);
        weight
    }

    fn put(&mut self, bytes: &[u8]) {
        self.out.extend(bytes.iter().rev());
    }

    fn pointer(&mut self, end: usize, to: State) -> Vec<u8> {
        let near = number((end - self.at[&to]) * 2);
        *self.far.entry(to).or_default() += near.len().saturating_sub(2);
        match self.shared.get(&to).map(|place| number(place * 2 + 1)) {
            Some(shared) if shared.len() < near.len() => shared,
            _ => near,
        }
    }

    fn node(&mut self, state: State) {
        if self.at.contains_key(&state) {
            return;
        }
        let states = self.states;
        let (word, ways) = &states[state];
        let mut last: Vec<_> = Vec::new();
        let mut inner: Vec<_> = Vec::new();
        for (unit, to) in ways {
            let rank = self.ranks[unit];
            if *to == 0 {
                last.push(rank);
            } else {
                inner.push((self.weight(*to), rank, *to));
            }
        }
        last.sort_unstable();
        // The smallest new one comes directly behind, then the others by size.
        inner.sort_unstable();
        let new = inner.iter().position(|way| !self.at.contains_key(&way.2));
        let first = (!inner.is_empty()).then(|| inner.remove(new.unwrap_or(0)));
        for way in inner.iter().rev() {
            self.node(way.2);
        }
        if let Some((_, rank, to)) = first {
            if self.at.contains_key(&to) {
                let pointer = self.pointer(self.out.len(), to);
                self.put(&pointer);
                self.put(&[0x80]);
            } else {
                self.node(to);
            }
            if !word && ways.len() == 1 && rank < 128 {
                self.put(&[rank as u8]);
                self.at.insert(state, self.out.len());
                return;
            }
        }
        inner.sort_unstable_by_key(|way| way.1);
        let count = inner.len() + usize::from(first.is_some());
        let head = 0x80 | u8::from(*word) << 6 | last.len().min(7) as u8 * 8 | count.min(7) as u8;
        let mut bytes = vec![head];
        for many in [last.len(), count] {
            if many >= 7 {
                bytes.extend(number(many - 7));
            }
        }
        bytes.extend(ranks(last.into_iter()));
        bytes.extend(first.iter().flat_map(|way| number(way.1)));
        bytes.extend(ranks(inner.iter().map(|way| way.1)));
        let end = self.out.len();
        for way in &inner {
            bytes.extend(self.pointer(end, way.2));
        }
        self.put(&bytes);
        self.at.insert(state, self.out.len());
    }
}

fn pack(words: &BTreeSet<Vec<u16>>) -> Vec<u8> {
    let Automaton { states, start } = Automaton::new(words);
    let mut uses = HashMap::<u16, usize>::new();
    for (unit, _) in states.iter().flat_map(|state| &state.1) {
        *uses.entry(*unit).or_default() += 1;
    }
    let mut characters: Vec<_> = uses.keys().copied().collect();
    characters.sort_unstable();
    let mut frequent = characters.clone();
    frequent.sort_by_key(|unit| std::cmp::Reverse(uses[unit]));
    let rank: HashMap<_, _> = frequent.iter().enumerate().map(|(i, u)| (*u, i)).collect();

    // The first pass finds out which nodes are worth a place in the table.
    let mut shared = Vec::new();
    let mut writer = None;
    for _ in 0..2 {
        let pass = writer.insert(Writer {
            states: &states,
            ranks: rank.clone(),
            shared: shared.iter().enumerate().map(|(i, s)| (*s, i)).collect(),
            out: Vec::new(),
            at: HashMap::new(),
            weights: HashMap::new(),
            far: HashMap::new(),
        });
        let mut starts = states[start].1.clone();
        starts.sort_unstable_by_key(|(unit, _)| rank[unit]);
        for (_, to) in starts {
            // Also the end of all words, for a character that is a word and starts no other.
            if to == 0 && !pass.at.contains_key(&0) {
                pass.put(&[0x80 | 0x40]);
                pass.at.insert(0, pass.out.len());
            }
            pass.node(to);
        }
        if shared.is_empty() {
            let mut far: Vec<_> = pass.far.iter().filter(|(_, bytes)| **bytes > 3).collect();
            far.sort_unstable_by_key(|(state, bytes)| (std::cmp::Reverse(**bytes), **state));
            shared = far.into_iter().map(|(state, _)| *state).collect();
        }
    }
    let writer = writer.unwrap();
    let place = |state: Option<&State>| {
        let place = state.map_or(0xff_ffff, |state| writer.out.len() - writer.at[state]);
        (place as u32).to_le_bytes().into_iter().take(3)
    };

    let mut index = [255; 256];
    let mut pages: Vec<u8> = Vec::new();
    for (i, unit) in characters.iter().enumerate() {
        let [low, high] = unit.to_le_bytes().map(usize::from);
        if index[high] == 255 {
            index[high] = (pages.len() / 34) as u8;
            pages.extend((i as u16).to_le_bytes());
            pages.extend([0; 32]);
        }
        let bits = pages.len() - 32;
        pages[bits + low / 8] |= 1 << (low % 8);
    }
    let starts: HashMap<_, _> = states[start].1.iter().copied().collect();
    let mut file = Vec::new();
    for count in [pages.len() / 34, characters.len(), shared.len()] {
        file.extend(u16::try_from(count).unwrap().to_le_bytes());
    }
    file.extend(index);
    file.extend(pages);
    file.extend(characters.iter().flat_map(|u| (rank[u] as u16).to_le_bytes()));
    file.extend(characters.iter().flat_map(|u| place(starts.get(u))));
    file.extend(shared.iter().flat_map(|state| place(Some(state))));
    file.extend(writer.out.iter().rev());
    file
}

fn original<M>(name: &'static str) -> BTreeSet<Vec<u16>>
where
    M: DataMarker<DataStruct = DictionaryBreakData<'static>>,
    Baked: DataProvider<M>,
{
    let name = DataMarkerAttributes::from_str_or_panic(name);
    let response: DataResponse<M> = Baked
        .load(DataRequest {
            id: DataIdentifierBorrowed::for_marker_attributes(name),
            ..Default::default()
        })
        .unwrap();
    let words: Vec<String> = match response.payload.get() {
        DictionaryBreakData::Char16Trie(trie) => trie.iter2().map(|(word, _)| word).collect(),
        DictionaryBreakData::ZeroTrie { alphabet, trie } => {
            let alphabet: Vec<char> = alphabet.iter_chars().collect();
            let word = |key: String| key.bytes().map(|b| alphabet[usize::from(b)]).collect();
            trie.iter().map(|(key, _)| word(key)).collect()
        }
        DictionaryBreakData::Words(_) => unreachable!("the original data has no such form"),
    };
    words.iter().map(|w| w.encode_utf16().collect()).collect()
}

/// Compares every node of the file, with every character, with the automaton.
fn check(file: &[u8], words: &BTreeSet<Vec<u16>>) {
    let Automaton { states, start } = Automaton::new(words);
    let characters: BTreeSet<u16> = words.iter().flatten().copied().collect();
    let mut found = BTreeSet::new();
    let mut open = vec![(start, Vec::new())];
    while let Some((state, begin)) = open.pop() {
        for (unit, to) in &states[state].1 {
            let word = [begin.as_slice(), &[*unit]].concat();
            if states[*to].0 {
                found.insert(word.clone());
            }
            open.push((*to, word));
        }
    }
    assert!(found == *words, "the automaton has other words");

    let mut seen = HashMap::from([(start, Words::new(file).cursor())]);
    let mut open = vec![start];
    while let Some(state) = open.pop() {
        for unit in &characters {
            let mut cursor = seen[&state].clone();
            cursor.step32(u32::from(*unit));
            let ways = &states[state].1;
            let way = ways.binary_search_by_key(unit, |way| way.0).ok();
            let Some((_, to)) = way.map(|i| ways[i]) else {
                assert!(!cursor.is_word() && cursor.is_empty());
                continue;
            };
            assert_eq!(cursor.is_word(), states[to].0);
            assert_eq!(cursor.is_empty(), to == 0);
            if let Some(before) = seen.get(&to) {
                assert!(cursor == *before);
            } else {
                seen.insert(to, cursor);
                open.push(to);
            }
        }
    }
    assert_eq!(seen.len(), states.len());
}

fn main() {
    let write = |name: &str, words: BTreeSet<Vec<u16>>| {
        let file = pack(&words);
        check(&file, &words);
        let path = format!("{}/data/{name}.words", env!("CARGO_MANIFEST_DIR"));
        std::fs::write(path, &file).unwrap();
        println!("{name}: {} words, {} bytes", words.len(), file.len());
    };
    std::thread::scope(|scope| {
        for name in ["burmesedict", "khmerdict", "laodict", "thaidict"] {
            scope.spawn(move || write(name, original::<SegmenterDictionaryExtendedV2>(name)));
        }
        write("cjdict", original::<SegmenterDictionaryAutoV2>("cjdict"));
    });
}
