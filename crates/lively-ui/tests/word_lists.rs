//! `third_party/icu_segmenter` has smaller word lists for the scripts that do not put spaces
//! between words. Lines and words must break exactly as with the original lists, which the
//! library still reads when it is given `Baked`.
use icu_segmenter::{
    LineSegmenter, WordSegmenter, options::LineBreakOptions, options::WordBreakOptions,
    provider::Baked,
};

const SAMPLES: [&str; 12] = [
    "ผู้ใช้สามารถติดตั้งโปรแกรมคอมพิวเตอร์ได้ด้วยตนเอง ทุกสองสัปดาห์ ภาษาไทยภาษาไทย",
    "ตั้งค่าวิดีโอเป็นวอลเปเปอร์บนเดสก์ท็อปของคุณ แล้วหยุดชั่วคราวเมื่อเล่นเกมแบบเต็มหน้าจอ",
    "ປະເທດລາວມີພົນລະເມືອງປະມານເຈັດລ້ານຄົນ ພາສາລາວພາສາລາວ",
    "ព្រះរាជាណាចក្រកម្ពុជាជាប្រទេសមួយនៅអាស៊ីអាគ្នេយ៍ ភាសាខ្មែរភាសាខ្មែរ",
    "မြန်မာနိုင်ငံသည်အရှေ့တောင်အာရှတွင်တည်ရှိသည် မြန်မာစာမြန်မာစာ",
    "这个程序可以把视频设置为桌面壁纸。研究生命起源，龟山岛龟山岛",
    "這個程式可以把影片設定為桌面背景，並在全螢幕遊戲時暫停。",
    "動画を壁紙として設定します。エディターエディター、こんにちは世界",
    "コンピューターソフトウェアエンジニアリング",
    "𠮷野家で𩸽を食べる𠀀𠀁𠀂 e\u{301}ก\u{301}\u{302}า",
    "Mixed ไทย中文 text, 123 ຄົນ and ខ្មែរ!",
    "",
];

/// Characters of these scripts in a random order: many beginnings of words, few whole ones.
fn mixtures() -> Vec<String> {
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let mut random = move |below: u32| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 33) as u32 % below
    };
    let common: Vec<char> = SAMPLES.concat().chars().collect();
    let mut texts = Vec::new();
    for (first, last) in [
        (0xe01, 0xe4e),
        (0xe81, 0xedf),
        (0x1000, 0x109f),
        (0x1780, 0x17dd),
        (0x3041, 0x30ff),
        (0x4e00, 0x9fff),
    ] {
        for length in 1..=120 {
            let text = (0..length).map(|_| match random(3) {
                0 => common[random(common.len() as u32) as usize],
                _ => char::from_u32(first + random(last - first + 1)).unwrap(),
            });
            texts.push(text.collect());
        }
    }
    texts
}

#[test]
fn lines_and_words_break_as_with_the_original_lists() {
    let mut texts: Vec<String> = SAMPLES.map(String::from).to_vec();
    texts.extend(mixtures());
    // The interface itself, and its words one after the other without the spaces.
    for language in ["ja-JP", "my-MM", "zh-CN", "zh-Hant"] {
        let path = format!("{}/resources/{language}.json", env!("CARGO_MANIFEST_DIR"));
        let file = std::fs::read_to_string(path).unwrap();
        texts.push(file.split_whitespace().collect());
        texts.push(file);
    }

    let words = WordSegmenter::new_dictionary(Default::default());
    let lines = LineSegmenter::new_dictionary(Default::default());
    let old_words =
        WordSegmenter::try_new_dictionary_unstable(&Baked, WordBreakOptions::default()).unwrap();
    let old_lines =
        LineSegmenter::try_new_dictionary_unstable(&Baked, LineBreakOptions::default()).unwrap();
    let mut breaks = 0;
    for text in &texts {
        let new: Vec<_> = words.segment_str(text).collect();
        let old: Vec<_> = old_words.as_borrowed().segment_str(text).collect();
        assert_eq!(new, old, "words of {text}");
        breaks += new.len();
        let new: Vec<_> = lines.segment_str(text).collect();
        let old: Vec<_> = old_lines.as_borrowed().segment_str(text).collect();
        assert_eq!(new, old, "lines of {text}");
    }
    assert!(breaks > 40_000, "{breaks}");
    // The documented example, so that both cannot be wrong together.
    let breaks: Vec<_> = words.segment_str("ทุกสองสัปดาห์").collect();
    assert_eq!(breaks, [0, 9, 18, 39]);
}
