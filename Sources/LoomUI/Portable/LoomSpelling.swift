#if LOOM_PORTABLE
import CLoomBridge
import LoomBridge

public enum LoomSpellingScript: UInt8, Sendable {
    case latin, greek, cyrillic, armenian, hebrew, arabic, devanagari, bengali, gurmukhi, gujarati, tamil, telugu, kannada, malayalam, sinhala, georgian, hangul

    public init?(tag: String) { self.init(rawValue: loom_spelling_script(tag, tag.utf8.count)) }
}

public final class LoomSpellingDictionary: Sendable {
    fileprivate let object: LoomBridgeObject

    public init?(affixes: [UInt8], words: [UInt8]) {
        guard let object = try? LoomBridgeObject(loom_spelling_open(affixes, affixes.count, words, words.count)) else { return nil }
        self.object = object
    }
}

public enum LoomSpellingNews: Equatable, Sendable {
    case checked(right: [String], wrong: [String])
    case failed([String])
    case changed
}

public protocol LoomSpellingService: AnyObject {
    var onNews: ((LoomSpellingNews) -> Void)? { get set }
    func check(_ word: String, _ script: LoomSpellingScript)
    func suggestions(for word: String, _ script: LoomSpellingScript, limit: Int, isWanted: @escaping @Sendable () -> Bool, done: @escaping ([String]) -> Void)
    func learn(_ word: String, _ script: LoomSpellingScript, done: @escaping (Bool) -> Void)
}

public final class LoomSpellingChecker {
    public typealias Load = (LoomSpellingScript, @escaping ([LoomSpellingDictionary]) -> Void) -> Void
    public typealias Work = (_ find: @escaping @Sendable () -> [String], _ done: @escaping ([String]) -> Void) -> Void

    public var onChange: (() -> Void)?
    public private(set) var revision = 0

    private static let mostAsks = 8
    private let load: Load
    private let work: Work
    private let keep: (String) -> Void
    private let service: LoomSpellingService?
    private let speller: LoomBridgeObject?
    private var id: UInt64 { speller?.id ?? 0 }

    public init(learned: some Sequence<String> = [], keep: @escaping (String) -> Void = { _ in }, work: @escaping Work = { find, done in done(find()) }, service: LoomSpellingService? = nil, load: @escaping Load) {
        let learned = Self.packed(learned)
        (self.keep, self.work, self.load, self.service) = (keep, work, load, service)
        speller = try? LoomBridgeObject(loom_speller_open(learned, learned.count, service != nil))
        service?.onNews = { [weak self] in self?.take($0) }
    }

    public func misspellings(in text: String) -> [Range<Int>] { check(Array(text.utf16)).wrong }

    public func check(_ letters: [UInt16], around part: Range<Int>? = nil, typingAt caret: Int? = nil, inTurns: Bool = false) -> (range: Range<Int>, typed: Range<Int>?, wrong: [Range<Int>]) {
        let part = part ?? 0..<letters.count
        var asks = 0
        while true {
            asks += 1
            let before = revision, answer = loom_speller_check(id, letters, letters.count, part.lowerBound, part.upperBound, caret ?? -1, inTurns)
            guard let rows = try? answer.numbers().map(Int.init), rows.count >= 6 else { return (part, nil, []) }
            let first = 6 + rows[5], missing = rows[6..<first].compactMap { LoomSpellingScript(rawValue: UInt8($0)) }
            if rows[4] > 0 { for word in Self.words(loom_speller_asked(id)) { word.script.map { service?.check(word.text, $0) } } }
            missing.forEach(startLoading)
            guard missing.isEmpty, revision == before || asks > Self.mostAsks else { continue }
            return (rows[0]..<rows[1], rows[2] < rows[3] ? rows[2]..<rows[3] : nil, stride(from: first, to: rows.count, by: 2).map { rows[$0]..<rows[$0 + 1] })
        }
    }

    public func suggestions(for word: String, limit: Int = 8, isWanted: @escaping @Sendable () -> Bool = { true }, done: @escaping ([String]) -> Void) {
        let letters = Array(word.utf16)
        if limit > 0, let service, let (text, script) = Self.words(loom_speller_system_word(id, letters, letters.count)).first, let script {
            return service.suggestions(for: text, script, limit: limit, isWanted: isWanted, done: done)
        }
        let answer = loom_speller_search(id, letters, letters.count), search = try? LoomBridgeObject(answer)
        work({
            guard limit > 0, let search else { return [] }
            return Self.merged((0..<answer.length).map { place in isWanted() ? search.use { (try? loom_speller_found($0, place, limit).bytes()) ?? [] } : [] }, limit)
        }, done)
    }

    public func correction(for word: String, startsSentence: Bool, isWanted: @escaping @Sendable () -> Bool = { true }, done: @escaping (String?) -> Void) {
        let letters = Array(word.utf16)
        guard loom_spelling_may_change(letters, letters.count, startsSentence) else { return done(nil) }
        suggestions(for: word, isWanted: isWanted) {
            let words = Self.packed([word] + $0)
            done(Self.lists(loom_spelling_choice(words, words.count)).first.map { String(decoding: $0, as: UTF8.self) })
        }
    }

    public func ignore(_ word: String) {
        let letters = Array(word.utf16)
        if loom_speller_ignore(id, letters, letters.count) { announce() }
    }

    public func learn(_ word: String) {
        let letters = Array(word.utf16)
        guard let (text, script) = Self.words(loom_speller_learn(id, letters, letters.count)).first else { return }
        if let service, let script {
            service.learn(text, script) { [keep] in if !$0 { keep(text) } }
        } else {
            keep(text)
        }
        announce()
    }

    public static func merged(_ lists: [[String]], limit: Int) -> [String] { merged(lists.map(packed), limit) }

    private static func merged(_ lists: [[UInt8]], _ limit: Int) -> [String] {
        let lists = Array(lists.joined(separator: [0xFF]))
        return Self.lists(loom_spelling_merged(lists, lists.count, limit)).map { String(decoding: $0, as: UTF8.self) }
    }

    private static func packed(_ words: some Sequence<String>) -> [UInt8] { words.flatMap { Array($0.utf8) + [0xFE] } }

    private static func lists(_ answer: LoomBridgeAnswer) -> [ArraySlice<UInt8>] { ((try? answer.bytes()) ?? []).split(separator: 0xFE, omittingEmptySubsequences: false).dropLast() }

    private static func words(_ answer: LoomBridgeAnswer) -> [(text: String, script: LoomSpellingScript?)] {
        lists(answer).map { (String(decoding: $0.dropFirst(), as: UTF8.self), LoomSpellingScript(rawValue: $0[$0.startIndex] ^ 0x40)) }
    }

    private func startLoading(_ script: LoomSpellingScript) {
        load(script) { [weak self] found in
            guard let self else { return }
            let ids = found.map(\.object.id)
            if withExtendedLifetime(found, { loom_speller_load(self.id, script.rawValue, ids, ids.count) }) { self.announce() }
        }
    }

    private func take(_ news: LoomSpellingNews) {
        let (kind, lists): (UInt32, [[String]])
        switch news {
        case let .checked(right, wrong): (kind, lists) = (LOOM_SPELLING_CHECKED, [right, wrong])
        case let .failed(words): (kind, lists) = (LOOM_SPELLING_FAILED, [words])
        case .changed: (kind, lists) = (LOOM_SPELLING_CHANGED, [])
        }
        let words = Array(lists.map(Self.packed).joined(separator: [0xFF]))
        if loom_speller_take(id, kind, words, words.count) { announce() }
    }

    private func announce() {
        revision += 1
        onChange?()
    }
}
#endif
