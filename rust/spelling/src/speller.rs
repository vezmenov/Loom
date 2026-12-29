use crate::{
    check::Checker,
    dictionary::Dictionary,
    field::{LONGEST_TURN, MOST_LETTERS, Turn},
    letters::{Letters, canonical},
    text::{MiddleDot, Script, Word, words},
};
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    sync::Arc,
    time::Duration,
};

const MOST_KNOWN: usize = 4096;
const MOST_ANSWERS: usize = 16_384;

pub struct Question<'a> {
    pub letters: &'a [u16],
    pub around: Range<usize>,
    pub caret: Option<usize>,
    pub in_turns: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Checked {
    pub range: Range<usize>,
    pub typed: Option<Range<usize>>,
    pub wrong: Vec<Range<usize>>,
    pub missing: Vec<Script>,
}

pub enum News<'a> {
    Checked { right: Vec<&'a str>, wrong: Vec<&'a str> },
    Failed(Vec<&'a str>),
    Changed,
}

#[derive(Default)]
enum Source {
    #[default]
    Missing,
    Awaited,
    Own(Vec<Arc<Dictionary>>),
    System,
}

impl Source {
    fn middle_dot(&self) -> MiddleDot {
        match self {
            Self::System => MiddleDot::Asked,
            Self::Own(dictionaries) => dictionaries.iter().any(|dictionary| dictionary.uses_middle_dot()).into(),
            Self::Missing | Self::Awaited => MiddleDot::Splits,
        }
    }
}

pub struct Speller {
    has_system: bool,
    sources: [Source; Script::ALL.len()],
    learned: HashSet<Vec<u16>>,
    ignored: HashSet<Vec<u16>>,
    known: HashMap<Vec<u16>, bool>,
    answers: Answers,
    asked: Vec<(Script, Vec<u16>)>,
}

pub struct Search {
    word: Vec<u16>,
    dictionaries: Vec<Arc<Dictionary>>,
}

impl Search {
    pub fn count(&self) -> usize {
        self.dictionaries.len()
    }

    pub fn found(&self, dictionary: usize, limit: usize) -> Option<Vec<Vec<u16>>> {
        Some(self.dictionaries.get(dictionary)?.suggestions_utf16(&self.word, limit))
    }
}

pub fn plain(word: &[u16]) -> (Option<Script>, Vec<u16>) {
    match words(word, 0..word.len()).into_iter().next() {
        Some(first) => (Some(first.script), first.letters),
        None => (None, word.to_vec()),
    }
}

fn key(word: &str) -> Vec<u16> {
    canonical(&word.encode_utf16().collect::<Vec<_>>()).into_owned()
}

pub fn merged<'a>(lists: &[Vec<&'a str>], limit: usize) -> Vec<&'a str> {
    let mut result = Vec::<&str>::new();
    for place in 0..lists.iter().map(Vec::len).max().unwrap_or(0) {
        for word in lists.iter().filter_map(|list| list.get(place)) {
            if !result.iter().any(|known| loom_strings::equal(known, word)) {
                result.push(*word);
            }
        }
    }
    result.truncate(limit);
    result
}

impl Speller {
    pub fn new<'a>(learned: impl IntoIterator<Item = &'a str>, has_system: bool) -> Self {
        Self {
            has_system,
            sources: Default::default(),
            learned: learned.into_iter().map(key).collect(),
            ignored: HashSet::new(),
            known: HashMap::new(),
            answers: Answers::default(),
            asked: Vec::new(),
        }
    }

    pub fn load(&mut self, script: Script, dictionaries: Vec<Arc<Dictionary>>) -> bool {
        self.sources[script as usize] = match dictionaries.is_empty() {
            true if self.has_system => Source::System,
            true => return false,
            false => Source::Own(dictionaries),
        };
        self.known.clear();
        true
    }

    pub fn check(&mut self, question: Question<'_>) -> Checked {
        let (most_letters, longest_turn) = if question.in_turns { (MOST_LETTERS, LONGEST_TURN) } else { (usize::MAX, Duration::MAX) };
        let turn = Turn::new(question.letters, question.around, most_letters, question.caret);
        let mut missing = Vec::new();
        for word in turn.words() {
            let source = &mut self.sources[word.script as usize];
            if matches!(source, Source::Missing) {
                *source = Source::Awaited;
                missing.push(word.script);
            }
        }
        if !missing.is_empty() {
            return Checked { range: turn.range, missing, ..Checked::default() };
        }
        let mut desk = Desk::new(self, turn.words().count());
        let sources = desk.sources;
        let (range, wrong) = turn.check(longest_turn, |word, found| {
            word.misspellings(found, || sources[word.script as usize].middle_dot(), |piece| desk.accepts(piece));
        });
        Checked { range, typed: turn.typed(), wrong, missing }
    }

    pub fn take_asked(&mut self) -> Vec<(Script, Vec<u16>)> {
        std::mem::take(&mut self.asked)
    }

    pub fn asked(&self) -> usize {
        self.asked.len()
    }

    pub fn take(&mut self, news: News<'_>) -> bool {
        self.answers.take(news)
    }

    pub fn ignore(&mut self, word: &[u16]) -> bool {
        let is_new = self.ignored.insert(canonical(&plain(word).1).into_owned());
        if is_new {
            self.known.clear();
        }
        is_new
    }

    pub fn learn(&mut self, word: &[u16]) -> Option<(Option<Script>, Vec<u16>)> {
        let (script, word) = plain(word);
        if !self.learned.insert(canonical(&word).into_owned()) {
            return None;
        }
        self.known.clear();
        Some((script.filter(|&script| self.asks_system(script)), word))
    }

    pub fn system_word(&self, word: &[u16]) -> Option<(Script, Vec<u16>)> {
        let (script, word) = plain(word);
        Some((script.filter(|&script| self.asks_system(script))?, word))
    }

    pub fn search(&self, word: &[u16]) -> Search {
        let (script, word) = plain(word);
        let dictionaries = match script.map(|script| &self.sources[script as usize]) {
            Some(Source::Own(dictionaries)) => dictionaries.clone(),
            _ => Vec::new(),
        };
        Search { word, dictionaries }
    }

    fn asks_system(&self, script: Script) -> bool {
        matches!(self.sources[script as usize], Source::System)
    }
}

struct Desk<'a, 'w> {
    sources: &'a [Source; Script::ALL.len()],
    checkers: [Vec<Checker<'a>>; Script::ALL.len()],
    learned: &'a HashSet<Vec<u16>>,
    ignored: &'a HashSet<Vec<u16>>,
    known: &'a mut HashMap<Vec<u16>, bool>,
    passing: Option<HashMap<&'w [u16], bool>>,
    answers: &'a mut Answers,
    asked: &'a mut Vec<(Script, Vec<u16>)>,
}

impl<'a, 'w> Desk<'a, 'w> {
    fn new(speller: &'a mut Speller, words: usize) -> Self {
        Self {
            sources: &speller.sources,
            checkers: std::array::from_fn(|_| Vec::new()),
            learned: &speller.learned,
            ignored: &speller.ignored,
            known: &mut speller.known,
            passing: (words > MOST_KNOWN).then(|| HashMap::with_capacity(words)),
            answers: &mut speller.answers,
            asked: &mut speller.asked,
        }
    }

    fn accepts(&mut self, piece: &'w Word) -> bool {
        match &self.sources[piece.script as usize] {
            Source::Missing | Source::Awaited => true,
            Source::System => {
                for part in piece.parts.iter().filter(|part| part.letters.len() > 1) {
                    self.system_accepts(part);
                }
                self.system_accepts(piece)
            }
            Source::Own(dictionaries) => self.is_listed(&piece.letters) || self.own_accepts(piece, dictionaries),
        }
    }

    fn system_accepts(&mut self, word: &Word) -> bool {
        if self.is_listed(&word.letters) {
            return true;
        }
        if self.answers.needs(&word.letters) {
            self.asked.push((word.script, word.letters.clone()));
        }
        !self.answers.wrong.contains(&*canonical(&word.letters))
    }

    fn own_accepts(&mut self, word: &'w Word, dictionaries: &'a [Arc<Dictionary>]) -> bool {
        let known = match &self.passing {
            Some(passing) => passing.get(word.letters.as_slice()),
            None => self.known.get(&word.letters),
        };
        if let Some(&answer) = known {
            return answer;
        }
        let checkers = &mut self.checkers[word.script as usize];
        if checkers.is_empty() {
            checkers.extend(dictionaries.iter().map(|dictionary| dictionary.checker()));
        }
        let answer = checkers.iter_mut().any(|checker| checker.accepts(&word.letters));
        if let Some(passing) = &mut self.passing {
            passing.insert(&word.letters, answer);
        } else {
            if self.known.len() >= MOST_KNOWN {
                self.known.clear();
            }
            self.known.insert(word.letters.clone(), answer);
        }
        answer
    }

    fn is_listed(&self, word: &[u16]) -> bool {
        if self.ignored.is_empty() && self.learned.is_empty() {
            return false;
        }
        let word = &*canonical(word);
        if self.ignored.contains(word) || self.learned.contains(word) {
            return true;
        }
        let (letters, Some((&first, rest))) = (Letters::usual(), word.split_first()) else {
            return false;
        };
        !self.learned.is_empty()
            && letters.is_upper(first)
            && !rest.iter().any(|&letter| letters.is_upper(letter))
            && self.learned.contains(&letters.lowered(word))
    }
}

#[derive(Default)]
struct Answers {
    right: HashSet<Vec<u16>>,
    older: HashSet<Vec<u16>>,
    asked: HashSet<Vec<u16>>,
    wrong: HashSet<Vec<u16>>,
}

impl Answers {
    fn needs(&mut self, word: &[u16]) -> bool {
        let word = &*canonical(word);
        if self.right.contains(word) || self.wrong.contains(word) {
            return false;
        }
        if self.older.contains(word) {
            self.keep(word.to_vec());
            return false;
        }
        !self.asked.contains(word) && self.asked.insert(word.to_vec())
    }

    fn take(&mut self, news: News<'_>) -> bool {
        match news {
            News::Checked { right, wrong } => {
                for word in right.into_iter().map(key) {
                    self.asked.remove(&word);
                    self.keep(word);
                }
                let known = self.wrong.len();
                for word in wrong.into_iter().map(key) {
                    self.asked.remove(&word);
                    if self.wrong.len() < MOST_ANSWERS {
                        self.wrong.insert(word);
                    }
                }
                self.wrong.len() > known
            }
            News::Failed(words) => {
                for word in words {
                    self.asked.remove(&key(word));
                }
                false
            }
            News::Changed => {
                *self = Self::default();
                true
            }
        }
    }

    fn keep(&mut self, word: Vec<u16>) {
        if self.right.len() >= MOST_ANSWERS {
            self.older = std::mem::take(&mut self.right);
        }
        self.right.insert(word);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_have_a_limit() {
        let mut answers = Answers::default();
        let words = |prefix: &str| -> Vec<String> { (0..MOST_ANSWERS).map(|number| format!("{prefix}r{number}")).collect() };
        fn checked<'a>(right: &'a [String], wrong: &'a [String]) -> News<'a> {
            News::Checked { right: right.iter().map(String::as_str).collect(), wrong: wrong.iter().map(String::as_str).collect() }
        }
        let units = |word: &str| word.encode_utf16().collect::<Vec<_>>();
        let (first, second, third) = (words(""), words("a"), words("b"));
        assert!(!answers.take(checked(&first, &[])));
        assert!(!answers.needs(&units("r0")));
        assert!(!answers.take(checked(&second, &[])));
        assert!(!answers.needs(&units("r5")));
        assert!(!answers.take(checked(&third, &[])));
        assert!(answers.needs(&units("r7")));
        assert!(!answers.needs(&units("r7")));
        assert!(!answers.needs(&units("br7")));
        assert!(answers.take(checked(&[], &first)));
        assert!(!answers.take(checked(&[], &["more".into()])));
        assert!(!answers.wrong.contains(&units("more")));
        assert_eq!(answers.wrong.len(), MOST_ANSWERS);
    }
}
