#![forbid(unsafe_code)]

use crate::{LoomBridgeAnswer, bytes, find, keep};
use loom_spelling::{Dictionary, News, Question, QuoteMarks, Script, Search, Speller, merged, plain};
use std::sync::{Mutex, PoisonError};

const WORD_END: u8 = 0xFE;
const LIST_END: u8 = 0xFF;
const SCRIPT: u8 = 0x40;
const NO_SCRIPT: u8 = b' ';

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LoomSpellingRange {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) ok: bool,
    pub(crate) starts_sentence: bool,
}

pub(crate) fn words(text: Option<&[u16]>) -> LoomBridgeAnswer {
    bytes(|| {
        let text = text.filter(|text| u32::try_from(text.len()).is_ok())?;
        let places = loom_spelling::words(text, 0..text.len())
            .into_iter()
            .map(|word| word.range);
        let ends = places.flat_map(|place| [place.start, place.end]);
        Some(ends.flat_map(|end| (end as u32).to_le_bytes()).collect())
    })
}

pub(crate) fn open(affixes: Option<&[u8]>, words: Option<&[u8]>) -> LoomBridgeAnswer {
    keep(Dictionary::word_count, || {
        Dictionary::read(affixes?, words?)
    })
}

pub(crate) fn finished(text: Option<&[u16]>) -> LoomSpellingRange {
    text.and_then(loom_spelling::finished).map_or(LoomSpellingRange::default(), |found| LoomSpellingRange {
        start: found.word.range.start,
        end: found.word.range.end,
        ok: true,
        starts_sentence: found.starts_sentence,
    })
}

pub(crate) fn script(tag: Option<&[u8]>) -> u8 {
    tag.and_then(|tag| std::str::from_utf8(tag).ok())
        .and_then(Script::of_tag)
        .map_or(u8::MAX, |script| script as u8)
}

pub(crate) fn may_change(word: Option<&[u16]>, starts_sentence: bool) -> bool {
    word.is_some_and(|word| loom_spelling::may_change_utf16(&plain(word).1, starts_sentence))
}

pub(crate) fn choice(words: Option<&[u8]>) -> LoomBridgeAnswer {
    bytes(|| {
        let mut words = listed(words?)?.into_iter().map(units);
        let word = plain(&words.next()?).1;
        let found: Vec<_> = words.collect();
        let found: Vec<_> = found.iter().map(Vec::as_slice).collect();
        Some(joined(loom_spelling::choice_utf16(&word, &found).iter().map(|word| utf8(word))))
    })
}

pub(crate) fn merge(lists: Option<&[u8]>, limit: usize) -> LoomBridgeAnswer {
    bytes(|| {
        let lists: Vec<_> = lists?.split(|&byte| byte == LIST_END).map(listed).collect::<Option<_>>()?;
        Some(joined(merged(&lists, limit).into_iter().map(|word| word.as_bytes().to_vec())))
    })
}

pub(crate) fn languages(letters: Option<&[u16]>, languages: Option<&[u8]>) -> LoomBridgeAnswer {
    bytes(|| {
        let code = |script: Option<Script>| script.map_or(0, |script| script as u8 + 1);
        let rows = loom_spelling::quote_languages(letters?, &listed(languages?)?);
        Some(joined(rows.into_iter().map(|(script, language)| format!("{} {language}", code(script)).into_bytes())))
    })
}

pub(crate) fn open_speller(learned: Option<&[u8]>, has_system: bool) -> LoomBridgeAnswer {
    keep(|_| 0, || Some(Mutex::new(Speller::new(listed(learned?)?, has_system))))
}

pub(crate) fn load(speller: u64, script: u8, dictionaries: Option<&[u64]>) -> bool {
    let kept = dictionaries.and_then(|ids| ids.iter().map(|&id| find::<Dictionary>(id)).collect::<Option<Vec<_>>>());
    let script = Script::ALL.get(usize::from(script));
    kept.zip(script).and_then(|(kept, &script)| change(speller, |speller| speller.load(script, kept))).unwrap_or(false)
}

pub(crate) fn check(speller: u64, text: Option<&[u16]>, start: usize, end: usize, caret: isize, in_turns: bool) -> LoomBridgeAnswer {
    bytes(|| {
        let letters = text.filter(|text| u32::try_from(text.len()).is_ok())?;
        let question = Question { letters, around: start..end, caret: usize::try_from(caret).ok(), in_turns };
        let (found, asked) = change(speller, |speller| (speller.check(question), speller.asked()))?;
        let typed = found.typed.unwrap_or_default();
        let head = [found.range.start, found.range.end, typed.start, typed.end, asked, found.missing.len()];
        let missing = found.missing.iter().map(|&script| script as usize);
        let wrong = found.wrong.iter().flat_map(|range| [range.start, range.end]);
        let mut rows = Vec::with_capacity(size_of::<u32>() * (head.len() + missing.len() + 2 * found.wrong.len()));
        rows.extend(head.into_iter().chain(missing).chain(wrong).flat_map(|number| (number as u32).to_le_bytes()));
        Some(rows)
    })
}

pub(crate) fn asked(speller: u64) -> LoomBridgeAnswer {
    bytes(|| {
        let words = change(speller, Speller::take_asked)?;
        Some(joined(words.iter().map(|(script, word)| tagged(Some(*script), word))))
    })
}

pub(crate) fn take(speller: u64, news: u32, words: Option<&[u8]>) -> bool {
    let lists = || words?.split(|&byte| byte == LIST_END).map(listed).collect::<Option<Vec<_>>>();
    let Some(mut lists) = lists().map(Vec::into_iter) else { return false };
    let mut next = || lists.next().unwrap_or_default();
    let news = match news {
        0 => News::Checked { right: next(), wrong: next() },
        1 => News::Failed(next()),
        2 => News::Changed,
        _ => return false,
    };
    change(speller, |speller| speller.take(news)).unwrap_or(false)
}

pub(crate) fn ignore(speller: u64, word: Option<&[u16]>) -> bool {
    word.and_then(|word| change(speller, |speller| speller.ignore(word))).unwrap_or(false)
}

pub(crate) fn learn(speller: u64, word: Option<&[u16]>) -> LoomBridgeAnswer {
    bytes(|| {
        let (script, word) = change(speller, |speller| word.and_then(|word| speller.learn(word)))??;
        Some(joined([tagged(script, &word)].into_iter()))
    })
}

pub(crate) fn system_word(speller: u64, word: Option<&[u16]>) -> LoomBridgeAnswer {
    bytes(|| {
        let (script, word) = change(speller, |speller| word.and_then(|word| speller.system_word(word)))??;
        Some(joined([tagged(Some(script), &word)].into_iter()))
    })
}

pub(crate) fn search(speller: u64, word: Option<&[u16]>) -> LoomBridgeAnswer {
    keep(Search::count, || change(speller, |speller| word.map(|word| speller.search(word)))?)
}

pub(crate) fn found(search: u64, dictionary: usize, limit: usize) -> LoomBridgeAnswer {
    bytes(|| {
        let words = find::<Search>(search)?.found(dictionary, limit)?;
        Some(joined(words.iter().map(|word| utf8(word))))
    })
}

fn change<R>(speller: u64, work: impl FnOnce(&mut Speller) -> R) -> Option<R> {
    let speller = find::<Mutex<Speller>>(speller)?;
    let mut speller = speller.lock().unwrap_or_else(PoisonError::into_inner);
    Some(work(&mut speller))
}

fn listed(text: &[u8]) -> Option<Vec<&str>> {
    let mut words: Vec<_> = text.split(|&byte| byte == WORD_END).collect();
    words.pop().filter(|rest| rest.is_empty())?;
    words.into_iter().map(|word| std::str::from_utf8(word).ok()).collect()
}

fn joined(words: impl Iterator<Item = Vec<u8>>) -> Vec<u8> {
    words.flat_map(|word| word.into_iter().chain([WORD_END])).collect()
}

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn utf8(word: &[u16]) -> Vec<u8> {
    String::from_utf16_lossy(word).into_bytes()
}

fn tagged(script: Option<Script>, word: &[u16]) -> Vec<u8> {
    let mut out = vec![script.map_or(NO_SCRIPT, |script| script as u8 | SCRIPT)];
    out.extend(utf8(word));
    out
}

pub(crate) fn substitutions(letters: Option<&[u16]>, shift: usize, quotes: bool, dashes: bool, marks: Option<&[u16]>) -> LoomBridgeAnswer {
    bytes(|| {
        let letters = letters.filter(|letters| u32::try_from(letters.len()).is_ok())?;
        let table = quote_marks(marks?)?;
        let marks = |script: Option<Script>| {
            let code = script.map_or(0, |script| script as u16 + 1);
            table.iter().find(|entry| entry.0 == code).or(table.first()).map_or(PLAIN_MARKS, |entry| entry.1)
        };
        let mut found = if quotes { loom_spelling::quotes(letters, marks) } else { Vec::new() };
        if dashes {
            found.extend(loom_spelling::dashes(letters));
        }
        let mut out = Vec::new();
        for change in found.iter().filter(|change| change.location >= shift) {
            let head = [change.is_dash.into(), change.location as u32, change.length as u32, change.replacement.len() as u32];
            let units = change.replacement.iter().map(|&unit| u32::from(unit));
            out.extend(head.into_iter().chain(units).flat_map(u32::to_le_bytes));
        }
        Some(out)
    })
}

const PLAIN_MARKS: QuoteMarks<'static> = QuoteMarks { open: &[0x201C], close: &[0x201D], inner_open: &[0x2018], inner_close: &[0x2019] };

fn quote_marks(mut data: &[u16]) -> Option<Vec<(u16, QuoteMarks<'_>)>> {
    let mut table = Vec::new();
    while let Some((&code, rest)) = data.split_first() {
        data = rest;
        let mut next = || {
            let (&count, rest) = data.split_first()?;
            let (mark, rest) = rest.split_at_checked(count.into())?;
            data = rest;
            Some(mark)
        };
        table.push((code, QuoteMarks { open: next()?, close: next()?, inner_open: next()?, inner_close: next()? }));
    }
    Some(table)
}
