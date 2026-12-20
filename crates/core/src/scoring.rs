use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use encoding_rs::{BIG5, Encoding, GB18030, GBK, SHIFT_JIS, UTF_8};

type Codec = &'static Encoding;

pub(super) fn detect<'a>(
    names: impl Iterator<Item = &'a [u8]> + Clone,
) -> (Codec, Vec<&'static str>) {
    let names = names.filter(|name| !name.is_ascii());
    let mut detector = EncodingDetector::new(Iso2022JpDetection::Deny);
    let mut chinese = GBK;
    for raw in names.clone() {
        detector.feed(raw, false);
        detector.feed(b"\n", false);
        // encoding_rs shares the GB18030 decoder with GBK. Only the four-byte
        // form needs the broader label. Check at character boundaries.
        if has_four_byte_form(raw) {
            chinese = GB18030;
        }
    }
    detector.feed(&[], true);
    let guess = detector.guess(None, Utf8Detection::Allow);
    let guess = if guess == GBK || guess == GB18030 {
        chinese
    } else {
        guess
    };
    let mut ranked = Vec::new();
    for codec in [UTF_8, chinese, BIG5, SHIFT_JIS, guess] {
        if ranked.iter().any(|&(other, _)| other == codec) {
            continue;
        }
        let score = names
            .clone()
            .try_fold(i64::from(codec == guess), |sum, raw| {
                let text = codec.decode_without_bom_handling_and_without_replacement(raw)?;
                Some(sum + score_name(codec, raw, &text))
            });
        if let Some(score) = score {
            ranked.push((codec, score));
        }
    }
    ranked.sort_by_key(|&(_, score)| std::cmp::Reverse(score));
    let Some(&(winner, best)) = ranked.first() else {
        // Preserve best-effort listing for damaged or mixed-encoding archives.
        return (guess, Vec::new());
    };
    let mut close = Vec::new();
    for (codec, score) in ranked {
        // A one-point detector vote alone cannot resolve a tie.
        if best - score > 1 {
            break;
        }
        if !close.iter().any(|&other: &Codec| {
            names.clone().all(|raw| {
                other.decode_without_bom_handling(raw).0 == codec.decode_without_bom_handling(raw).0
            })
        }) {
            close.push(codec);
        }
    }
    let ambiguous = if close.len() > 1 {
        close.into_iter().map(Encoding::name).collect()
    } else {
        Vec::new()
    };
    (winner, ambiguous)
}

fn has_four_byte_form(mut raw: &[u8]) -> bool {
    while let Some((&first, rest)) = raw.split_first() {
        raw = rest;
        if (0x81..=0xfe).contains(&first) {
            if matches!(raw, [b'0'..=b'9', 0x81..=0xfe, b'0'..=b'9', ..]) {
                return true;
            }
            raw = raw.get(1..).unwrap_or_default();
        }
    }
    false
}

fn score_name(codec: Codec, raw: &[u8], text: &str) -> i64 {
    // Count evidence per input byte so single-byte decoders cannot win by
    // producing more characters. Strict UTF-8 is strong evidence in any script.
    let mut score = 0;
    let mut previous = None;
    let mut bytes = raw.iter().copied();
    for c in text.chars() {
        if c.is_ascii() {
            previous = c.is_ascii_alphabetic().then_some("Latin");
            bytes.next();
            continue;
        }
        if codec == UTF_8 {
            score += 2 * c.len_utf8() as i64;
            // Adjacent letters from unrelated alphabets and isolated modifiers
            // are less plausible than a consistent word in any one script.
            let script = match c {
                '\u{00c0}'..='\u{024f}' => Some("Latin"),
                '\u{0370}'..='\u{03ff}' => Some("Greek"),
                '\u{0400}'..='\u{052f}' => Some("Cyrillic"),
                '\u{0590}'..='\u{05ff}' => Some("Hebrew"),
                '\u{0300}'..='\u{036f}' if previous.is_some() => previous,
                '\u{02b0}'..='\u{036f}' => {
                    score -= 5;
                    None
                }
                _ => None,
            };
            if previous.is_some() && script.is_some() && previous != script {
                score -= 5;
            }
            previous = script;
        } else if codec == GBK || codec == GB18030 || codec == BIG5 || codec == SHIFT_JIS {
            let lead = bytes.next().unwrap_or_default();
            if codec == SHIFT_JIS && (0xa1..=0xdf).contains(&lead) {
                // Runs of half-width kana are a common misreading of Chinese.
                score -= 1;
                continue;
            }
            let trail = bytes.next().unwrap_or_default();
            // GB2312 level one, Big5 frequent characters, JIS level one/kana.
            score += if codec == BIG5 {
                if (0xa4..=0xc5).contains(&lead) { 3 } else { 0 }
            } else if codec == SHIFT_JIS {
                if matches!(lead, 0x82..=0x83 | 0x88..=0x98) {
                    4
                } else {
                    0
                }
            } else if trail.is_ascii_digit() {
                bytes.nth(1);
                2
            } else if (0xb0..=0xd7).contains(&lead) && trail >= 0xa1 {
                4
            } else {
                0
            };
        } else {
            score += 1;
        }
        if c.is_control() || matches!(c, '\u{e000}'..='\u{f8ff}' | '\u{fffd}') {
            score -= 8;
        }
    }
    score
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_names() {
        for name in ["图片", "图纸", "通知", "学习", "小说", "文档", "相册"] {
            let (raw, _, _) = GBK.encode(name);
            assert_eq!(detect([raw.as_ref()].into_iter()).0, GBK, "{name}");
        }
    }

    #[test]
    fn distinct_close_candidates_in_rank_order() {
        assert_eq!(
            detect(["©.txt".as_bytes()].into_iter()),
            (UTF_8, vec!["UTF-8", "GBK"])
        );
    }

    #[test]
    fn utf8_scripts_and_ascii() {
        for name in [
            "notes.txt",
            "café.txt",
            "cafe\u{301}",
            "дом",
            "φως",
            "日本語",
            "🌏",
        ] {
            assert_eq!(detect([name.as_bytes()].into_iter()).0, UTF_8, "{name}");
        }
        assert!(detect(["notes.txt".as_bytes()].into_iter()).1.is_empty());
    }

    #[test]
    fn independent_names() {
        let (codec, close) = detect([&b"\xc2"[..], &b"\xa9"[..]].into_iter());
        assert_ne!(codec, UTF_8);
        assert!(!close.contains(&"GBK"));
    }
}
