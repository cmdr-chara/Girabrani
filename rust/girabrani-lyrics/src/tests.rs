use super::*;

fn parse(input: &str) -> Vec<Line> {
    read(input.as_bytes()).unwrap()
}

#[test]
fn arbitrary_seeks_find_the_same_cues_as_a_linear_scan() {
    let verse = ["  luce  blu", "", "caffè\t東京", "a b c d"];
    for count in 0..=verse.len() {
        for duration in 0..=32 {
            let lines = by_bar(&verse[..count], duration);
            for ms in (0..=duration + 1).rev() {
                let now = i64::from(ms);
                let current = lines.iter().rposition(|line| line.start_ms.unwrap() <= now);
                assert_eq!(active(&lines, ms), current);
                let mut next = lines
                    .iter()
                    .filter_map(|line| line.start_ms)
                    .find(|&t| t > now);
                if let Some(i) = current {
                    let line = &lines[i];
                    let word = line
                        .words
                        .iter()
                        .find(|w| w.start_ms <= now && now < w.end_ms.unwrap());
                    assert_eq!(line.word_at(ms).map(|w| &w.bytes), word.map(|w| &w.bytes));
                    next = line
                        .words
                        .iter()
                        .flat_map(|w| [w.start_ms, w.end_ms.unwrap()])
                        .filter(|&t| t > now)
                        .chain(next)
                        .min();
                }
                assert_eq!(next_change(&lines, ms), next);
            }
        }
    }
}

#[test]
fn boundaries_and_reverse_seeks() {
    let lines = parse("[00:00.25]A\n[00:03.2]B");
    assert_eq!(active(&[], 100), None);
    for (ms, expected) in [
        (0, None),
        (250, Some(0)),
        (3200, Some(1)),
        (5000, Some(1)),
        (3199, Some(0)),
    ] {
        assert_eq!(active(&lines, ms), expected);
    }
}

#[test]
fn unicode_ranges_terminal_tag_and_reverse_seek() {
    let lines = parse("[00:01]<00:01> 歌😀<00:02>かな <00:03>\n[00:04]\n[00:05]Fine");
    let line = &lines[0];
    assert_eq!(&*line.text, "歌😀かな");
    for (ms, value) in [(2000, "かな"), (1999, "歌😀")] {
        assert_eq!(&line.text[line.word_at(ms).unwrap().bytes.clone()], value);
    }
    assert!(line.word_at(3000).is_none());
    assert_eq!(active(&lines, 4500), Some(1));
    assert_eq!(&*lines[1].text, "");
    for (ms, expected) in [
        (0, 1000),
        (1100, 2000),
        (2000, 3000),
        (3100, 4000),
        (4000, 5000),
    ] {
        assert_eq!(next_change(&lines, ms), Some(expected));
    }
}

#[test]
fn repeated_cues_offsets_and_stable_order() {
    let lines = parse(
        "\u{feff}[ti:Test]\r[00:01][00:10]<00:01>A [00:02]B<00:03>\r\n[00:01]C\n[offset:-500]",
    );
    assert_eq!(active(&lines, 1500), Some(0));
    assert_eq!(lines[0].note.as_deref(), Some("C"));
    assert_eq!(lines[1].start_ms, Some(10500));
    assert_eq!(lines[1].words[1].start_ms, 11500);
    assert_eq!(lines[1].words[1].end_ms, Some(12500));
    assert_eq!(parse("[00:00.123]A\n[offset:+250]")[0].start_ms, Some(0));
    assert_eq!(
        parse("[00:00.123]A\n[offset:-9223372036854775808]")[0].start_ms,
        Some(i64::MAX)
    );
}

#[test]
fn inconsistent_tags_keep_line_text() {
    for source in [
        "[00:01]<00:02>A<00:01>B",
        "[00:01]<00:01>A<00:05>B\n[00:04]Next",
    ] {
        let lines = parse(source);
        assert_eq!(&*lines[0].text, "AB");
        assert!(lines[0].words.is_empty());
    }
    let lines = parse("[Chorus]\r\n\r\n[00:99]Still readable\n");
    assert_eq!(lines.len(), 3);
    assert_eq!(active(&lines, 10000), None);
    assert_eq!(next_change(&lines, 0), None);
}

#[test]
fn bounded_input_and_expansion() {
    for text in ["[ar:A]", "[00:01]\n[00:02]", "<tt>lyrics</tt>", "A\0B", ""] {
        assert!(read(text.as_bytes()).is_none());
    }
    assert!(read(&[0xff][..]).is_none());
    assert!(read("a".repeat(128 * 1024 + 1).as_bytes()).is_none());
    assert!(read("a\n".repeat(5000).as_bytes()).is_none());
    let expanded = "[00:01]".repeat(4100) + "A<00:02>B<00:03>C<00:04>D<00:05>E";
    assert!(read(expanded.as_bytes()).is_none());
}

#[test]
fn demo_words_use_only_their_bar() {
    assert!(by_bar(&[], 4000).is_empty());
    let pauses = by_bar(&["", " \t", "è qui"], 3000);
    assert!(pauses[..2].iter().all(|line| line.words.is_empty()));
    assert_eq!(pauses[2].words[0].start_ms, 2000);
    let lines = by_bar(&["un filo di sole.", "è qui"], 4000);
    assert_eq!(lines[0].word_at(850).unwrap().bytes, 3..7);
    assert_eq!(lines[1].word_at(2000).unwrap().bytes, 0..2);
    assert!(lines[1].word_at(4000).is_none());
}

#[test]
fn lines_at_the_same_time_become_one_verse_with_notes() {
    let lines = parse(
        "[00:01]<00:01>時は<00:02>まくらぎ<00:03>\n[00:01]Toki wa makura gi\n[00:01]Time is a sleeper\n[00:04]風\n[00:04]風\n[00:06]\n[00:06]Kaze",
    );
    assert_eq!(lines.len(), 3);
    assert_eq!(&*lines[0].text, "時はまくらぎ");
    assert_eq!(lines[0].words.len(), 2);
    assert_eq!(
        lines[0].note.as_deref(),
        Some("Toki wa makura gi\nTime is a sleeper")
    );
    assert_eq!(lines[1].note, None);
    assert_eq!((&*lines[2].text, &lines[2].note), ("Kaze", &None));
}

#[test]
fn japanese_verses_get_a_reading_unless_the_file_has_one() {
    let read = |text: &str| crate::read(text.as_bytes()).unwrap();
    // Without a dictionary the lines only say that one would help.
    let mut waiting = read("[00:01]私は東京へ行く");
    assert!(waiting[0].reading.is_none() && crate::wants_readings(&waiting));
    assert!(crate::romaji::open("embedded://ipadic"));
    crate::add_readings(&mut waiting);
    assert_eq!(
        waiting[0].reading.as_deref(),
        Some("Watashi wa toukyou e iku")
    );
    for settled in ["[00:01]Hello", "[00:01]时间", "[00:01]かぜ\n[00:01]Wind"] {
        assert!(!crate::wants_readings(&read(settled)), "{settled}");
    }
    let lines = read(
        "[00:01]狂った時計 刻む命 こぼれてく記憶の砂\n[00:02]消えてしまうの I wish I was there\n\
         [00:03]私は東京へ行く\n[00:04]一人きりで愛してる\n[00:05]Hello\n[00:06]青空\n\
         [00:07]風\n[00:07]Wind\n[00:08]こんにちは、ティーカップ！",
    );
    let readings: Vec<_> = lines.iter().map(|line| line.reading.as_deref()).collect();
    assert_eq!(
        readings,
        [
            Some("Kurutta tokei kizamu inochi koboreteku kioku no suna"),
            Some("Kiete shimau no I wish I was there"),
            Some("Watashi wa toukyou e iku"),
            Some("Hitori kiri de aishiteru"),
            None,
            Some("Aozora"),
            None,
            Some("Konnichiwa, tii kappu!"),
        ]
    );
    assert_eq!(lines[6].note.as_deref(), Some("Wind"));
    // Without kana the same characters may be Chinese.
    assert!(read("[00:01]时间\n[00:02]青空")[1].reading.is_none());
}
