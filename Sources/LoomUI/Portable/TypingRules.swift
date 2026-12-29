#if LOOM_PORTABLE
import CLoomBridge
import Foundation
import LoomBridge

struct LoomQuoteMarks: Equatable {
    let open: String
    let close: String
    let innerOpen: String
    let innerClose: String

    init(open: String, close: String, innerOpen: String, innerClose: String) {
        (self.open, self.close, self.innerOpen, self.innerClose) = (open, close, innerOpen, innerClose)
    }

    init(language: String) {
        let locale = Locale(identifier: language)
        self.init(open: locale.quotationBeginDelimiter ?? "\u{201C}", close: locale.quotationEndDelimiter ?? "\u{201D}",
                  innerOpen: locale.alternateQuotationBeginDelimiter ?? "\u{2018}", innerClose: locale.alternateQuotationEndDelimiter ?? "\u{2019}")
    }
}

enum LoomTypingRules {
    typealias Kinds = LoomTextCheckingSession.SubstitutionKinds
    typealias Candidate = LoomTextCheckingSession.SubstitutionCandidate

    static func substitutions(_ kinds: Kinds, in text: NSString, range: NSRange, languages: [String] = Locale.preferredLanguages) -> [Candidate] {
        guard kinds.contains(.quote) || kinds.contains(.dash) else { return [] }
        let start = text.paragraphRange(for: NSRange(location: range.location, length: 0)).location
        let letters = Array(text.substring(with: NSRange(location: start, length: NSMaxRange(range) - start)).utf16)
        let names: [UInt8] = languages.flatMap { Array($0.utf8) + [0xFE] }
        let used = kinds.contains(.quote) ? (try? loom_typing_languages(letters, letters.count, names, names.count).bytes()) ?? [] : []
        let marks = used.split(separator: 0xFE).flatMap { row -> [UInt16] in
            let row = String(decoding: row, as: UTF8.self).split(separator: " ", maxSplits: 1, omittingEmptySubsequences: false)
            guard row.count == 2, let code = UInt16(row[0]) else { return [] }
            let marks = LoomQuoteMarks(language: String(row[1]))
            return [code] + [marks.open, marks.close, marks.innerOpen, marks.innerClose].flatMap { [UInt16(clamping: $0.utf16.count)] + $0.utf16 }
        }
        let answer = loom_typing_substitutions(letters, letters.count, range.location - start, kinds.contains(.quote), kinds.contains(.dash), marks, marks.count)
        let rows = (try? answer.numbers())?.map { Int($0) } ?? []
        var found: [Candidate] = [], at = 0
        while at + 4 <= rows.count, at + 4 + rows[at + 3] <= rows.count {
            let end = at + 4 + rows[at + 3], replacement = rows[at + 4 ..< end].map { UInt16(truncatingIfNeeded: $0) }
            found.append(Candidate(kind: rows[at] == 0 ? .quote : .dash, range: NSRange(location: rows[at + 1] + start, length: rows[at + 2]), replacement: String(decoding: replacement, as: UTF16.self)))
            at = end
        }
        return found
    }
}
#endif
