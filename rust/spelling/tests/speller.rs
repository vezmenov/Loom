use loom_spelling::{Checked, Dictionary, MiddleDot, News, Question, Script, Speller, merged, plain, quote_languages, words};
use std::{ops::Range, sync::Arc};

fn dictionary(affixes: &str, words: &str) -> Arc<Dictionary> {
    Arc::new(Dictionary::read(affixes.as_bytes(), words.as_bytes()).unwrap())
}

fn english() -> Arc<Dictionary> {
    dictionary("SET UTF-8\nTRY esianrtolcdugmphbyfvkwz'\n", "3\nhello\nworld\ncafé\n")
}

fn russian() -> Arc<Dictionary> {
    dictionary("SET UTF-8\nTRY оаитенрсвйлпкьыяудмзшбчгщюжцёхфэъ\n", "6\nмашина\nлампа\nпривет\nкто\nто\nпо-русски\n")
}

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

type Load = Box<dyn Fn(Script) -> Option<Vec<Arc<Dictionary>>>>;

struct Host {
    speller: Speller,
    load: Load,
    loaded: Vec<Script>,
}

impl Host {
    fn new(learned: &[&str], has_system: bool, load: impl Fn(Script) -> Option<Vec<Arc<Dictionary>>> + 'static) -> Self {
        Self { speller: Speller::new(learned.iter().copied(), has_system), load: Box::new(load), loaded: Vec::new() }
    }

    fn two_languages(learned: &[&str]) -> Self {
        let (english, russian) = (english(), russian());
        Self::new(learned, false, move |script| match script {
            Script::Latin => Some(vec![english.clone()]),
            Script::Cyrillic => Some(vec![russian.clone()]),
            _ => None,
        })
    }

    fn of(dictionaries: &[Arc<Dictionary>]) -> Self {
        let dictionaries = dictionaries.to_vec();
        Self::new(&[], false, move |_| Some(dictionaries.clone()))
    }

    fn system(learned: &[&str]) -> Self {
        let english = english();
        Self::new(learned, true, move |script| Some(if script == Script::Greek { vec![english.clone()] } else { Vec::new() }))
    }

    fn check(&mut self, letters: &[u16], around: Range<usize>, caret: Option<usize>, in_turns: bool) -> Checked {
        loop {
            let found = self.speller.check(Question { letters, around: around.clone(), caret, in_turns });
            if found.missing.is_empty() {
                return found;
            }
            for script in found.missing {
                self.loaded.push(script);
                if let Some(dictionaries) = (self.load)(script) {
                    self.speller.load(script, dictionaries);
                }
            }
        }
    }

    fn places(&mut self, text: &str) -> Vec<Range<usize>> {
        let letters = units(text);
        self.check(&letters, 0..letters.len(), None, false).wrong
    }

    fn marked(&mut self, text: &str) -> Vec<String> {
        let letters = units(text);
        self.places(text).into_iter().map(|range| String::from_utf16_lossy(&letters[range])).collect()
    }

    fn suggestions(&self, word: &str, limit: usize) -> Vec<String> {
        let search = self.speller.search(&units(word));
        assert!(search.found(search.count(), limit).is_none());
        let lists: Vec<Vec<String>> = (0..search.count())
            .map(|place| search.found(place, limit).unwrap().iter().map(|word| String::from_utf16_lossy(word)).collect())
            .collect();
        let lists: Vec<Vec<&str>> = lists.iter().map(|list| list.iter().map(String::as_str).collect()).collect();
        merged(&lists, limit).into_iter().map(String::from).collect()
    }

    fn questions(&mut self) -> Vec<String> {
        let count = self.speller.asked();
        let asked = self.speller.take_asked();
        assert_eq!((asked.len(), self.speller.asked()), (count, 0));
        asked.into_iter().map(|(_, word)| String::from_utf16_lossy(&word)).collect()
    }

    fn answer(&mut self, right: &[&str], wrong: &[&str]) -> bool {
        self.speller.take(News::Checked { right: right.to_vec(), wrong: wrong.to_vec() })
    }
}

#[test]
fn marks_cover_only_the_wrong_part() {
    let mut host = Host::two_languages(&[]);
    assert_eq!(host.marked("hello wrold, привет мошина"), ["wrold", "мошина"]);
    assert_eq!(host.marked("машина-лапма"), ["лапма"]);
    for space in ["\u{85}", "\u{1680}", "\u{202F}", "\u{205F}"] {
        assert_eq!(host.places(&format!("@durvo{space}wrold машина-лапма")), [7..12, 20..25]);
    }
    assert!(host.places("hello world").is_empty());
    assert_eq!(host.loaded, [Script::Latin, Script::Cyrillic]);
}

#[test]
fn signs_inside_catalan_french_and_hebrew_words_are_no_mistakes() {
    let catalan = dictionary("SET UTF-8\nTRY ií·\n", "5\npel·lícula\npel\nlel·la\ncol·locar-los\nlos\n");
    let french = dictionary("SET UTF-8\nTRY esn\nBREAK 2\nBREAK -\nBREAK ·\n", "3\nactuel\nle\nprofessionnel\n");
    let hebrew = dictionary("SET UTF-8\n", "4\nמנכ\"ל\nג'ירפה\nהגדרות\nשלום\n");
    let many = vec!["מנכ\"ל"; 30].join("\"");
    let table: [(&Arc<Dictionary>, &str, &[&str], Option<&str>); 16] = [
        (&catalan, "pel·lícula PEL·LÍCULA pel·lícula-pel col·locar-los SQL·LLM", &[], None),
        (&catalan, "pel·licula", &["pel·licula"], Some("pel·lícula")),
        (&catalan, "pel·lícula-pelk", &["pelk"], Some("pel")),
        (&catalan, "pelkl·lel·la", &["pelkl·lel·la"], None),
        (&catalan, "pel·licula-pelk", &["pel·licula", "pelk"], Some("pel·lícula")),
        (&french, "actuel·le·s professionnel·le actuel·le-actuel", &[], None),
        (&french, "professionel·le·s", &["professionel"], Some("professionnel")),
        (&french, "acteul·le·s", &["acteul"], Some("actuel")),
        (&french, "x-actuel·le·s", &["x-actuel"], Some("actuel")),
        (&french, "actuel·lookng CANCEL·LAT", &["lookng", "CANCEL"], None),
        (&hebrew, "מנכ\"ל מנכ״ל ג׳ירפה ב\"הגדרות\" ב\"מנכ״ל\" ב׳שלום-הגדרות מנכ\"ל-שלום מנכ\"ל2 א\"ב", &[], None),
        (&hebrew, "מנכ״ל-הגדררות", &["הגדררות"], Some("הגדרות")),
        (&hebrew, "WhatsAppב\"הגדרות\" abcב\"הגדרות\"", &[], None),
        (&hebrew, &many, &["מנכ"; 30], None),
        (&hebrew, "הגדררות\"שלום2\" abcב\"הגדררות\"", &["הגדררות", "הגדררות"], Some("הגדרות")),
        (&hebrew, "מנכ\"ק", &["מנכ"], None),
    ];
    for (dictionary, text, wrong, first) in table {
        let mut host = Host::of(&[dictionary.clone()]);
        assert_eq!(host.marked(text), wrong, "{text}");
        let found = wrong.first().and_then(|word| host.suggestions(word, 8).into_iter().next());
        assert_eq!(found.as_deref(), first, "{text}");
    }
}

#[test]
fn dots_follow_any_dictionary_of_the_same_script() {
    let text = "pel·lícula xpel·licula2 pel·licula-pelk";
    let plain = dictionary("SET UTF-8\n", "1\npel\n");
    let catalan = dictionary("SET UTF-8\nTRY ·\n", "1\npel·lícula\n");
    assert_eq!(Host::of(&[plain.clone(), catalan]).places(text), [11..22, 24..34, 35..39]);
    assert_eq!(Host::of(&[plain]).places(text), [4..10, 11..15, 28..34, 35..39]);
}

#[test]
fn joined_ranges_survive_learning_and_ignoring() {
    let mut host = Host::of(&[dictionary("SET UTF-8\nTRY ·\n", "1\npel\n")]);
    let text = "👍🏽 pel·licula-pelk";
    assert_eq!(host.places(text), [5..15, 16..20]);
    assert_eq!(host.speller.learn(&units("pel·licula")), Some((None, units("pel·licula"))));
    assert_eq!(host.marked(text), ["pelk"]);
    assert!(host.speller.ignore(&units("pelk")));
    assert!(host.places(text).is_empty());
}

#[test]
fn invisible_and_unbreakable_hyphens_and_loose_marks_are_no_mistakes() {
    let mut host = Host::two_languages(&[]);
    assert!(host.places("hel\u{AD}lo кто\u{2011}то по\u{2011}русски").is_empty());
    assert!(host.places("hello caf\u{65}\u{301}").is_empty());
    assert_eq!(host.marked("машина\u{2011}лап\u{AD}ма"), ["лап\u{AD}ма"]);
    assert_eq!(host.suggestions("лап\u{AD}ма", 8)[0], "лампа");
}

#[test]
fn nothing_is_marked_until_the_dictionary_is_there() {
    let mut host = Host::new(&[], false, |_| None);
    assert!(host.places("wrold and wrold").is_empty());
    assert!(host.places("wrold").is_empty());
    assert!(host.suggestions("wrold", 8).is_empty());
    assert_eq!(host.loaded, [Script::Latin]);
    assert!(host.speller.load(Script::Latin, vec![english()]));
    assert_eq!(host.places("wrold"), [0..5]);
    assert_eq!(host.suggestions("wrold", 8)[0], "world");
    assert!(host.places("γεια σου hello").is_empty());
}

#[test]
fn suggestions_of_several_dictionaries_take_turns() {
    let first = dictionary("SET UTF-8\nTRY abcdt\n", "2\ncat\nbat\n");
    let second = dictionary("SET UTF-8\nTRY rh\n", "2\nrat\nhat\n");
    let mut host = Host::of(&[first, second]);
    assert_eq!(host.places("cat rat zat"), [8..11]);
    assert_eq!(host.suggestions("zat", 8), ["bat", "rat", "cat", "hat"]);
    assert_eq!(host.suggestions("zat", 1), ["bat"]);
    assert_eq!(merged(&[vec!["a", "b", "c"], vec!["b", "d"], vec![]], 3), ["a", "b", "d"]);
}

#[test]
fn a_search_keeps_its_dictionaries_while_others_are_loaded() {
    let mut host = Host::of(&[english()]);
    host.places("wrold");
    let search = host.speller.search(&units("wrold"));
    assert!(host.speller.load(Script::Latin, vec![dictionary("SET UTF-8\n", "1\nwrold\n")]));
    assert!(host.places("wrold").is_empty());
    assert_eq!(search.found(0, 1), Some(vec![units("world")]));
}

#[test]
fn ignored_and_learned_words() {
    let mut host = Host::two_languages(&["телега"]);
    assert_eq!(host.marked("loomy мошина Телега"), ["loomy", "мошина"]);
    assert!(host.speller.ignore(&units("loomy")));
    assert!(!host.speller.ignore(&units("loomy")));
    assert_eq!(host.marked("loomy мошина"), ["мошина"]);
    assert_eq!(host.speller.learn(&units("мо\u{AD}шина")), Some((None, units("мошина"))));
    assert_eq!(host.speller.learn(&units("мошина")), None);
    assert!(host.places("loomy мошина Мошина").is_empty());
    assert_eq!(host.marked("МОШИНА мошинА Loomy"), ["МОШИНА", "мошинА", "Loomy"]);
}

#[test]
fn a_learned_word_is_found_in_either_form_of_unicode() {
    let mut host = Host::two_languages(&["cafe\u{301}s"]);
    assert!(host.places("cafés cafe\u{301}s Cafés").is_empty());
    assert_eq!(host.speller.learn(&units("cafés")), None);
    let forms = [
        ("\u{958}\u{932}\u{92E}", "\u{915}\u{93C}\u{932}\u{92E}"),
        ("\u{623}\u{62E}", "\u{627}\u{654}\u{62E}"),
        ("\u{D55C}\u{AE00}", "\u{1112}\u{1161}\u{11AB}\u{1100}\u{1173}\u{11AF}"),
        ("e\u{323}\u{301}zq", "e\u{301}\u{323}zq"),
        ("\u{1F71}\u{3B2}", "\u{3AC}\u{3B2}"),
    ];
    for (one, other) in forms.into_iter().flat_map(|(one, other)| [(one, other), (other, one)]) {
        let dictionary = dictionary("SET UTF-8\n", "1\npel\n");
        let mut host = Host::of(&[dictionary]);
        assert_eq!(host.places(other).len(), 1, "{}", other.escape_unicode());
        assert!(host.speller.ignore(&units(one)));
        assert!(!host.speller.ignore(&units(other)));
        assert!(host.places(other).is_empty(), "{one} {other}");
        let mut host = Host::system(&[]);
        host.places(one);
        host.questions();
        assert!(host.answer(&[], &[other]) && !host.answer(&[], &[one]));
        assert_eq!(host.places(one).len(), 1, "{}", one.escape_unicode());
        assert!(host.questions().is_empty());
    }
    assert_eq!(merged(&[vec!["cafe\u{301}"], vec!["caf\u{E9}", "a"]], 8), ["cafe\u{301}", "a"]);
}

#[test]
fn long_text_checks_whole_text_and_matches_word_by_word() {
    let mut host = Host::two_languages(&[]);
    let letters = units(&"hello wrold машина-лапма привет мошина ".repeat(400));
    let whole = host.check(&letters, 0..letters.len(), None, false).wrong;
    let mut single = Vec::new();
    for word in words(&letters, 0..letters.len()) {
        let place = word.range.start;
        single.extend(host.check(&letters, word.range, None, false).wrong.into_iter().filter(|range| range.start >= place));
    }
    assert_eq!(whole.len(), 1_200);
    assert_eq!(whole, single);
    host.speller.learn(&units("wrold"));
    assert_eq!(host.check(&letters, 0..letters.len(), None, false).wrong.len(), 800);
}

#[test]
fn a_text_over_the_limit_of_known_words_is_checked_as_a_short_one() {
    let mut host = Host::two_languages(&["loomy"]);
    let many: String = (0..5_000).map(|number| format!("hello wrold loomy {}x ", "abcdefghij".chars().nth(number % 10).unwrap())).collect();
    let short = units("hello wrold loomy ax ");
    let one = host.check(&short, 0..short.len(), None, false).wrong;
    assert_eq!(one, [6..11, 18..20]);
    let letters = units(&many);
    let wanted: Vec<_> = (0..5_000).flat_map(|line| one.iter().map(move |range| range.start + line * 21..range.end + line * 21)).collect();
    assert_eq!(host.check(&letters, 0..letters.len(), None, false).wrong, wanted);
}

#[test]
fn the_word_at_the_caret_is_left_out_and_long_text_is_cut() {
    let mut host = Host::two_languages(&[]);
    let letters = units("wrold hello wrold");
    let found = host.check(&letters, 0..letters.len(), Some(17), false);
    assert_eq!((found.range, found.typed, found.wrong), (0..17, Some(12..17), vec![0..5]));
    let long = units(&"wrold ".repeat(2_000));
    let whole = host.check(&long, 0..long.len(), None, false);
    assert_eq!((whole.range, whole.wrong.len()), (0..12_000, 2_000));
    let turn = host.check(&long, 0..long.len(), None, true);
    assert!(turn.range.end <= 4_101, "{:?}", turn.range);
    assert_eq!(turn.wrong.len(), turn.range.end.div_ceil(6));
    let odd = [0xD800, 0x61, 0xDC00, 0x62, 0x301, 0xD800];
    for start in 0..=odd.len() + 2 {
        for end in 0..=odd.len() + 2 {
            host.check(&odd, start..end, Some(start), true);
        }
    }
    let none = host.check(&[], 0..0, Some(0), true);
    assert_eq!((none.range, none.typed, none.wrong), (0..0, None, vec![]));
}

#[test]
fn words_are_right_until_the_system_says_otherwise() {
    let mut host = Host::system(&[]);
    assert!(host.places("hello wrold wrold").is_empty());
    assert_eq!(host.questions(), ["hello", "wrold"]);
    assert!(host.places("hello wrold").is_empty());
    assert!(host.questions().is_empty());
    assert!(host.answer(&["hello"], &["wrold"]));
    assert_eq!(host.places("hello wrold wrold"), [6..11, 12..17]);
    assert!(host.questions().is_empty());
    assert!(!host.answer(&[], &["wrold"]));
    assert!(!host.answer(&["world"], &[]));
}

#[test]
fn a_word_with_a_sign_is_asked_whole_when_its_piece_is_wrong() {
    let mut host = Host::system(&[]);
    let text = "pel·lícula pel·licula";
    host.places(text);
    assert_eq!(host.questions(), ["pel", "lícula", "licula"]);
    host.answer(&["pel"], &["lícula", "licula"]);
    assert!(host.places(text).is_empty());
    assert_eq!(host.questions(), ["pel·lícula", "pel·licula"]);
    host.answer(&["pel·lícula"], &["pel·licula"]);
    assert_eq!(host.places(text), [15..21]);
}

#[test]
fn ranges_are_those_of_the_text_with_emoji_and_two_languages() {
    let mut host = Host::system(&[]);
    let text = "👍🏽 wrold привет 🇺🇦мошина @wrold #wrold https://wrold.com cafe\u{301}";
    host.places(text);
    assert_eq!(host.questions(), ["wrold", "привет", "мошина", "café"]);
    host.answer(&["привет", "café"], &["wrold", "мошина"]);
    assert_eq!(host.marked(text), ["wrold", "мошина"]);
    assert_eq!(host.places(text)[0], 5..10);
}

#[test]
fn only_the_wrong_part_of_a_word_with_a_hyphen_is_marked_at_once() {
    let mut host = Host::system(&[]);
    host.places("a hello");
    assert_eq!(host.questions(), ["hello"]);
    host.answer(&["hello"], &[]);
    host.places("well-knwon a-hello");
    assert_eq!(host.questions(), ["well", "knwon", "well-knwon", "a-hello"]);
    assert!(host.answer(&["well", "a-hello"], &["knwon", "well-knwon"]));
    assert_eq!(host.places("well-knwon a-hello"), [5..10]);
}

#[test]
fn failed_words_are_asked_again_and_a_change_forgets_every_answer() {
    let mut host = Host::system(&[]);
    host.places("a wrold");
    assert_eq!(host.questions(), ["wrold"]);
    assert!(!host.speller.take(News::Failed(vec!["wrold"])));
    assert!(host.places("wrold").is_empty());
    assert_eq!(host.questions(), ["wrold"]);
    host.answer(&["hello"], &["wrold"]);
    assert!(host.speller.take(News::Changed));
    assert!(host.places("hello wrold").is_empty());
    assert_eq!(host.questions(), ["hello", "wrold"]);
}

#[test]
fn a_script_with_a_dictionary_never_reaches_the_system() {
    let mut host = Host::system(&[]);
    host.places("γεια hello");
    host.places("γεια");
    assert_eq!(host.questions(), ["hello"]);
    assert_eq!(host.speller.system_word(&units("γεια")), None);
    assert_eq!(host.speller.system_word(&units("wro\u{AD}ld")), Some((Script::Latin, units("wrold"))));
    assert_eq!(host.speller.search(&units("wrold")).count(), 0);
    let mut without = Host::new(&[], false, |_| Some(Vec::new()));
    assert!(without.places("wrold").is_empty());
    assert!(without.questions().is_empty());
    assert_eq!(without.speller.system_word(&units("wrold")), None);
}

#[test]
fn ignored_and_learned_words_of_a_system() {
    let mut host = Host::system(&["loomish"]);
    host.places("loomish wrold teh knwon");
    assert_eq!(host.questions(), ["wrold", "teh", "knwon"]);
    host.answer(&[], &["wrold", "teh", "knwon"]);
    host.speller.ignore(&units("teh"));
    assert_eq!(host.places("wrold teh"), [0..5]);
    assert_eq!(host.speller.learn(&units("wro\u{AD}ld")), Some((Some(Script::Latin), units("wrold"))));
    assert_eq!(host.speller.learn(&units("wrold")), None);
    assert_eq!(host.places("wrold teh knwon"), [10..15]);
    host.speller.learn(&units("knwon"));
    assert!(host.places("wrold teh knwon").is_empty());
}

#[test]
fn the_script_of_a_tag() {
    let table = [
        ("ru-RU", Some(Script::Cyrillic)),
        ("sr-Latn-RS", Some(Script::Latin)),
        ("sr_Cyrl_BA", Some(Script::Cyrillic)),
        ("sr", Some(Script::Cyrillic)),
        ("uz-Cyrl-UZ", Some(Script::Cyrillic)),
        ("pa-Arab-PK", Some(Script::Arabic)),
        ("en", Some(Script::Latin)),
        ("de_DE", Some(Script::Latin)),
        ("ja-JP", None),
        ("mn-Mong-CN", None),
        ("th", None),
        ("", None),
        ("-", None),
    ];
    for (tag, script) in table {
        assert_eq!(Script::of_tag(tag), script, "{tag}");
    }
    for (place, script) in Script::ALL.into_iter().enumerate() {
        assert_eq!(script as usize, place);
    }
}

#[test]
fn quotes_take_the_language_of_their_script() {
    let letters = units("да hello γεια да 你好");
    let codes = |languages: &[&'static str]| quote_languages(&letters, languages);
    assert_eq!(codes(&[]), [(None, "en"), (Some(Script::Cyrillic), "ru"), (Some(Script::Latin), "en"), (Some(Script::Greek), "el")]);
    assert_eq!(codes(&["de-DE", "uk-UA", "fr"]), [(None, "de-DE"), (Some(Script::Cyrillic), "uk-UA"), (Some(Script::Latin), "de-DE"), (Some(Script::Greek), "el")]);
    assert_eq!(quote_languages(&[], &["sr-Latn", "ru"]), [(None, "sr-Latn")]);
}

#[test]
fn a_plain_word_has_no_invisible_letters() {
    assert_eq!(plain(&units("wro\u{AD}ld")), (Some(Script::Latin), units("wrold")));
    assert_eq!(plain(&units("42")), (None, units("42")));
    assert_eq!(plain(&[]), (None, Vec::new()));
    assert!(matches!((MiddleDot::from(true), MiddleDot::from(false)), (MiddleDot::Joins, MiddleDot::Splits)));
}
