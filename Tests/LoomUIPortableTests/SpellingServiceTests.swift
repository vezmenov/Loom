#if LOOM_PORTABLE
import LoomUI
import XCTest

private final class Service: LoomSpellingService {
    var onNews: ((LoomSpellingNews) -> Void)?
    var asked: [String] = []
    var searched: [String] = []
    var guesses: [String]?
    var learned: [String] = []
    var keeps = true
    var forgets = false

    func check(_ word: String, _ script: LoomSpellingScript) {
        asked.append(word)
        if forgets { onNews?(.changed) }
    }

    func suggestions(for word: String, _ script: LoomSpellingScript, limit: Int, isWanted: @escaping @Sendable () -> Bool, done: @escaping ([String]) -> Void) {
        searched.append(word)
        done(guesses ?? ["\(word) \(script) \(limit) \(isWanted())"])
    }

    func learn(_ word: String, _ script: LoomSpellingScript, done: @escaping (Bool) -> Void) {
        learned.append(word)
        done(keeps)
    }

    func answer(wrong: Set<String>) {
        let words = asked
        asked = []
        onNews?(.checked(right: words.filter { !wrong.contains($0) }, wrong: words.filter(wrong.contains)))
    }
}

final class SpellingServiceTests: XCTestCase {
    private var kept: [String] = []
    private let service = Service()
    private lazy var checker = checker()

    private func checker(learned: [String] = []) -> LoomSpellingChecker {
        let english = try? SpellingSamples.english()
        return LoomSpellingChecker(learned: learned, keep: { self.kept.append($0) }, service: service) { script, done in done(script == .greek ? [english].compactMap { $0 } : []) }
    }

    func testWordsAreRightUntilTheServiceSaysOtherwise() {
        var changes = 0
        checker.onChange = { changes += 1 }
        XCTAssertEqual(checker.misspellings(in: "hello wrold wrold"), [])
        XCTAssertEqual(service.asked, ["hello", "wrold"])
        XCTAssertEqual(changes, 1)
        XCTAssertEqual(checker.misspellings(in: "hello wrold"), [])
        XCTAssertEqual(service.asked, ["hello", "wrold"])
        service.answer(wrong: ["wrold"])
        XCTAssertEqual(changes, 2)
        XCTAssertEqual(checker.misspellings(in: "hello wrold wrold"), [6..<11, 12..<17])
        XCTAssertEqual(service.asked, [])
    }

    func testAWordWithASignIsAskedWholeWhenItsPieceIsWrong() {
        let text = "pel·lícula pel·licula"
        _ = checker.misspellings(in: text)
        XCTAssertEqual(service.asked, ["pel", "lícula", "licula"])
        service.answer(wrong: ["lícula", "licula"])
        XCTAssertEqual(checker.misspellings(in: text), [])
        XCTAssertEqual(service.asked, ["pel·lícula", "pel·licula"])
        service.answer(wrong: ["pel·licula"])
        XCTAssertEqual(checker.misspellings(in: text), [15..<21])
    }

    func testRightWordsAnnounceNothing() {
        _ = checker.misspellings(in: "hello")
        let revision = checker.revision
        service.answer(wrong: [])
        XCTAssertEqual(checker.revision, revision)
        _ = checker.misspellings(in: "wrold")
        service.answer(wrong: ["wrold"])
        XCTAssertEqual(checker.revision, revision + 1)
        service.onNews?(.checked(right: [], wrong: ["wrold"]))
        XCTAssertEqual(checker.revision, revision + 1)
    }

    func testRangesAreThoseOfTheTextWithEmojiAndTwoLanguages() {
        let text = "👍🏽 wrold привет 🇺🇦мошина @wrold #wrold https://wrold.com cafe\u{301}"
        _ = checker.misspellings(in: text)
        XCTAssertEqual(service.asked, ["wrold", "привет", "мошина", "café"])
        service.answer(wrong: ["wrold", "мошина"])
        let units = Array(text.utf16), found = checker.misspellings(in: text)
        XCTAssertEqual(found.map { String(decoding: units[$0], as: UTF16.self) }, ["wrold", "мошина"])
        XCTAssertEqual(found.first, 5..<10)
    }

    func testOnlyTheWrongPartOfAWordWithAHyphenIsMarkedAtOnce() {
        _ = checker.misspellings(in: "a hello")
        service.answer(wrong: [])
        _ = checker.misspellings(in: "well-knwon a-hello")
        XCTAssertEqual(service.asked, ["well", "knwon", "well-knwon", "a-hello"])
        let revision = checker.revision
        service.answer(wrong: ["knwon", "well-knwon"])
        XCTAssertEqual(checker.revision, revision + 1)
        XCTAssertEqual(checker.misspellings(in: "well-knwon a-hello"), [5..<10])
    }

    func testAFailedWordIsAskedAgain() {
        _ = checker.misspellings(in: "a wrold")
        service.asked = []
        service.onNews?(.failed(["wrold"]))
        XCTAssertEqual(checker.misspellings(in: "wrold"), [])
        XCTAssertEqual(service.asked, ["wrold"])
    }

    func testAChangeForgetsEveryAnswer() {
        _ = checker.misspellings(in: "hello wrold")
        service.answer(wrong: ["wrold"])
        let revision = checker.revision
        service.onNews?(.changed)
        XCTAssertEqual(checker.revision, revision + 1)
        XCTAssertEqual(checker.misspellings(in: "hello wrold"), [])
        XCTAssertEqual(service.asked, ["hello", "wrold"])
    }

    func testAServiceThatForgetsEveryAnswerAtOnceDoesNotHoldTheCheck() {
        service.forgets = true
        XCTAssertEqual(checker.misspellings(in: "hello wrold"), [])
        XCTAssertEqual(Set(service.asked), ["hello", "wrold"])
    }

    func testWordsWithLineBreaksStayWhole() {
        let checker = checker(learned: ["foo\nbar"])
        checker.learn("12\n34")
        XCTAssertEqual(kept, ["12\n34"])
        _ = checker.misspellings(in: "foo bar")
        XCTAssertEqual(service.asked, ["foo", "bar"])
        XCTAssertEqual(LoomSpellingChecker.merged([["a\nb", ""], ["cafe\u{301}", "caf\u{E9}"]], limit: 8), ["a\nb", "cafe\u{301}", ""])
    }

    func testAScriptWithADictionaryNeverReachesTheService() {
        _ = checker.misspellings(in: "γεια hello")
        _ = checker.misspellings(in: "γεια")
        XCTAssertEqual(service.asked, ["hello"])
    }

    func testIgnoredAndLearnedWordsOfAService() {
        let checker = checker(learned: ["loomish"])
        _ = checker.misspellings(in: "loomish wrold teh knwon")
        XCTAssertEqual(service.asked, ["wrold", "teh", "knwon"])
        service.answer(wrong: ["wrold", "teh", "knwon"])
        checker.ignore("teh")
        XCTAssertEqual(checker.misspellings(in: "wrold teh"), [0..<5])
        XCTAssertEqual(service.learned, [])
        checker.learn("wro\u{AD}ld")
        checker.learn("wrold")
        XCTAssertEqual(service.learned, ["wrold"])
        XCTAssertEqual(kept, [])
        XCTAssertEqual(checker.misspellings(in: "wrold teh knwon"), [10..<15])
        service.keeps = false
        checker.learn("knwon")
        XCTAssertEqual(kept, ["knwon"])
        XCTAssertEqual(checker.misspellings(in: "wrold teh knwon"), [])
    }

    func testSuggestionsComeFromTheService() {
        _ = checker.misspellings(in: "wrold")
        var guesses: [String] = []
        checker.suggestions(for: "wro\u{AD}ld", limit: 3) { guesses = $0 }
        XCTAssertEqual(guesses, ["wrold latin 3 true"])
        checker.suggestions(for: "wrold", limit: 0) { guesses = $0 }
        XCTAssertEqual(guesses, [])
        XCTAssertEqual(LoomSpellingChecker.merged([["a", "b", "c"], ["b", "d"], []], limit: 3), ["a", "b", "d"])
    }

    func testWithoutAServiceNothingChanges() {
        let checker = LoomSpellingChecker { _, done in done([]) }
        XCTAssertEqual(checker.misspellings(in: "wrold"), [])
        XCTAssertEqual(checker.revision, 0)
    }

    func testTheCheckerAsksItsDictionariesAndItsService() throws {
        let english = try SpellingSamples.english(), service = Service()
        service.guesses = ["world"]
        let own = LoomSpellingChecker { _, done in done([english]) }, served = LoomSpellingChecker(service: service) { _, done in done([]) }
        for checker in [own, served] {
            var answers: [String?] = []
            _ = checker.misspellings(in: "wrold")
            checker.correction(for: "wrold", startsSentence: false) { answers.append($0) }
            checker.correction(for: "Wrold", startsSentence: true) { answers.append($0) }
            checker.correction(for: "Wrold", startsSentence: false) { answers.append($0) }
            XCTAssertEqual(answers, ["world", "World", nil])
        }
        XCTAssertEqual(service.searched, ["wrold", "Wrold"])
    }

    func testTheScriptOfATag() {
        let tags: [String: LoomSpellingScript?] = ["ru-RU": .cyrillic, "sr-Latn-RS": .latin, "sr_Cyrl_BA": .cyrillic, "sr": .cyrillic, "uz-Cyrl-UZ": .cyrillic, "pa-Arab-PK": .arabic, "en": .latin,
                                                   "de_DE": .latin, "ja-JP": nil, "mn-Mong-CN": nil, "th": nil, "": nil, "-": nil]
        for (tag, script) in tags { XCTAssertEqual(LoomSpellingScript(tag: tag), script, tag) }
    }
}
#endif
