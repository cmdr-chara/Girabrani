//! Japanese verses in Latin letters, for lyrics files that carry no pronunciation.
use lindera::{dictionary::load_dictionary, mode::Mode, segmenter::Segmenter};
use std::{borrow::Cow, path::Path, sync::RwLock};

/// `None` until a dictionary is open. Lyrics then show without a pronunciation.
static SEGMENTER: RwLock<Option<Segmenter>> = RwLock::new(None);

/// Opens the dictionary in `folder`. Its files are mapped, so they take little memory.
pub fn load(folder: &Path) -> bool {
    folder.to_str().is_some_and(open)
}

pub(crate) fn open(uri: &str) -> bool {
    let Ok(dictionary) = load_dictionary(uri) else {
        return false;
    };
    let segmenter = Segmenter::new(Mode::Normal, dictionary, None);
    *SEGMENTER.write().unwrap() = Some(segmenter);
    true
}

/// Closes the dictionary, so its files can be deleted.
pub fn unload() {
    *SEGMENTER.write().unwrap() = None;
}

fn is_kana(c: char) -> bool {
    matches!(c, 'ぁ'..='ゖ' | 'ァ'..='ヺ' | 'ー')
}

fn is_japanese(c: char) -> bool {
    is_kana(c) || matches!(c, '々' | '〆' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}')
}

pub(crate) fn is_japanese_text(text: &str) -> bool {
    text.chars().any(is_japanese)
}

/// Kanji alone could be Chinese. Kana settles it.
pub(crate) fn has_kana(text: &str) -> bool {
    text.chars().any(is_kana)
}

/// The verse as it sounds, or `None` when nothing in it is Japanese.
pub(crate) fn romaji(text: &str) -> Option<String> {
    if !is_japanese_text(text) {
        return None;
    }
    let open = SEGMENTER.read().unwrap();
    let segmenter = open.as_ref()?;
    let mut words: Vec<String> = Vec::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let japanese = is_japanese(first);
        let end = rest
            .find(|c| is_japanese(c) != japanese)
            .unwrap_or(rest.len());
        let (run, after) = rest.split_at(end);
        rest = after;
        if japanese {
            words.extend(sounds(segmenter, run)?.iter().map(|word| spell(word)));
        } else {
            words.extend(run.split_whitespace().map(latin).filter(|w| !w.is_empty()));
        }
    }
    let mut line = String::new();
    for word in words {
        // Closing marks stay with the word before them, opening ones with the next.
        let joined = word.starts_with([',', '.', '!', '?', ')', '”', '~']);
        if !line.is_empty() && !joined && !line.ends_with(['(', '“']) {
            line.push(' ');
        }
        line.push_str(&word);
    }
    let first = line.chars().next()?;
    line.replace_range(..first.len_utf8(), &first.to_uppercase().to_string());
    Some(line)
}

/// Japanese punctuation as Latin text writes it.
fn latin(word: &str) -> String {
    word.chars()
        .filter(|c| *c != '・')
        .map(|c| match c {
            '、' | '，' => ',',
            '。' | '．' => '.',
            '！' => '!',
            '？' => '?',
            '（' => '(',
            '）' => ')',
            '「' | '『' => '“',
            '」' | '』' => '”',
            '〜' | '～' => '~',
            _ => c,
        })
        .collect()
}

/// The words of one Japanese run in katakana. Endings join the word they belong to.
fn sounds(segmenter: &Segmenter, run: &str) -> Option<Vec<String>> {
    let mut words: Vec<String> = Vec::new();
    let mut verbal = false;
    let mut tokens = segmenter.segment(Cow::Borrowed(run)).ok()?;
    let surfaces: Vec<_> = tokens.iter().map(|t| t.surface.to_string()).collect();
    let mut counted = false;
    for (at, token) in tokens.iter_mut().enumerate() {
        if std::mem::take(&mut counted) {
            continue;
        }
        let surface = &surfaces[at];
        // The dictionary reads these as a number and a counter.
        let people = match (surface.as_str(), surfaces.get(at + 1).map(String::as_str)) {
            ("一", Some("人")) => Some("ヒトリ"),
            ("二", Some("人")) => Some("フタリ"),
            _ => None,
        };
        if let Some(people) = people {
            words.push(people.to_owned());
            (counted, verbal) = (true, false);
            continue;
        }
        let details = token.details();
        // Part of speech, its kind and, in the eighth field, the reading.
        let detail = |at: usize| details.get(at).copied().unwrap_or("*");
        let (class, kind) = (detail(0), detail(1));
        let reading = match (class, surface.as_str()) {
            ("助詞", "は") => "ワ".to_owned(),
            ("助詞", "へ") => "エ".to_owned(),
            ("感動詞", "こんにちは") => "コンニチワ".to_owned(),
            ("感動詞", "こんばんは") => "コンバンワ".to_owned(),
            _ if surface.chars().all(is_kana) || detail(7) == "*" => katakana(surface),
            _ => detail(7).to_owned(),
        };
        let ending = !words.is_empty()
            && match class {
                "助動詞" => verbal && surface != "なら",
                "助詞" => verbal && kind == "接続助詞" && surface.chars().count() <= 2,
                "動詞" => {
                    // Spoken forms such as てる and ちゃう lean on the verb. しまう does not.
                    let short = surface.chars().count() == 1
                        || ["て", "で", "ちゃ", "じゃ", "と", "ど"]
                            .iter()
                            .any(|start| surface.starts_with(start));
                    verbal && (kind == "接尾" || kind == "非自立" && short)
                }
                "名詞" => kind == "接尾",
                _ => false,
            };
        match words.last_mut().filter(|_| ending) {
            Some(word) => word.push_str(&reading),
            None => words.push(reading),
        }
        verbal = matches!(class, "動詞" | "助動詞" | "形容詞") || ending && class == "助詞";
    }
    Some(words)
}

fn katakana(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            'ぁ'..='ゖ' => char::from_u32(c as u32 + 0x60).unwrap_or(c),
            _ => c,
        })
        .collect()
}

/// Hepburn letters. Long vowels keep their kana spelling, as lyrics usually do.
fn spell(word: &str) -> String {
    let kana: Vec<char> = word.chars().collect();
    let mut out = String::new();
    let mut double = false;
    let mut at = 0;
    while let Some(&c) = kana.get(at) {
        let next = kana.get(at + 1).copied();
        let pair = next.and_then(|next| blend(c, next));
        at += 1 + usize::from(pair.is_some());
        let sound = match (pair, c) {
            (Some(pair), _) => pair,
            (_, 'ッ') => {
                double = true;
                continue;
            }
            (_, 'ー') => {
                if let Some(vowel) = out.chars().last().filter(|v| "aeiou".contains(*v)) {
                    out.push(vowel);
                }
                continue;
            }
            (_, 'ン') => {
                let vowel = next.is_some_and(|next| "アイウエオヤユヨ".contains(next));
                out.push_str(if vowel { "n'" } else { "n" });
                continue;
            }
            // Characters the dictionary does not know stay as they are.
            _ => single(c).map_or_else(|| c.to_string(), str::to_owned),
        };
        if std::mem::take(&mut double) {
            match sound.chars().next() {
                Some('c') => out.push('t'),
                Some(first) if first.is_ascii() && !"aeiou".contains(first) => out.push(first),
                _ => {}
            }
        }
        out.push_str(&sound);
    }
    out
}

/// Two kana that make one sound, such as キャ or ティ.
fn blend(first: char, small: char) -> Option<String> {
    if let Some(at) = "ャュョ".chars().position(|c| c == small) {
        let base = single(first)?.strip_suffix('i').filter(|b| !b.is_empty())?;
        let glide = if matches!(base, "sh" | "ch" | "j") {
            ""
        } else {
            "y"
        };
        return Some(format!("{base}{glide}{}", ["a", "u", "o"][at]));
    }
    let at = "ァィゥェォ".chars().position(|c| c == small)?;
    let base = match first {
        'フ' => "f",
        'ウ' => "w",
        'ヴ' => "v",
        'テ' | 'ト' => "t",
        'デ' | 'ド' => "d",
        'シ' => "sh",
        'チ' => "ch",
        'ジ' => "j",
        'ツ' => "ts",
        'ク' => "kw",
        _ => return None,
    };
    Some(format!("{base}{}", ["a", "i", "u", "e", "o"][at]))
}

fn single(kana: char) -> Option<&'static str> {
    const ROWS: [(&str, [&str; 5]); 15] = [
        ("アイウエオ", ["a", "i", "u", "e", "o"]),
        ("ァィゥェォ", ["a", "i", "u", "e", "o"]),
        ("カキクケコ", ["ka", "ki", "ku", "ke", "ko"]),
        ("ガギグゲゴ", ["ga", "gi", "gu", "ge", "go"]),
        ("サシスセソ", ["sa", "shi", "su", "se", "so"]),
        ("ザジズゼゾ", ["za", "ji", "zu", "ze", "zo"]),
        ("タチツテト", ["ta", "chi", "tsu", "te", "to"]),
        ("ダヂヅデド", ["da", "ji", "zu", "de", "do"]),
        ("ナニヌネノ", ["na", "ni", "nu", "ne", "no"]),
        ("ハヒフヘホ", ["ha", "hi", "fu", "he", "ho"]),
        ("バビブベボ", ["ba", "bi", "bu", "be", "bo"]),
        ("パピプペポ", ["pa", "pi", "pu", "pe", "po"]),
        ("マミムメモ", ["ma", "mi", "mu", "me", "mo"]),
        ("ラリルレロ", ["ra", "ri", "ru", "re", "ro"]),
        ("ワヰヴヱヲ", ["wa", "i", "vu", "e", "o"]),
    ];
    match kana {
        'ヤ' | 'ャ' => Some("ya"),
        'ユ' | 'ュ' => Some("yu"),
        'ヨ' | 'ョ' => Some("yo"),
        'ヮ' => Some("wa"),
        'ヵ' => Some("ka"),
        'ヶ' => Some("ke"),
        _ => ROWS.iter().find_map(|(row, sounds)| {
            let at = row.chars().position(|c| c == kana)?;
            Some(sounds[at])
        }),
    }
}
