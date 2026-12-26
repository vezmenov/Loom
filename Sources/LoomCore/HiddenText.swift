import Foundation

public struct LoomHiddenText: Equatable {
    private let string: NSString
    private let spoilers: [NSRange]
    private var images: [NSRange: String] = [:]
    private var emojis: [NSRange: String] = [:]

    public init(_ string: NSString, spoilers: [NSRange], images: [(range: NSRange, name: String)] = [], emojis: [(range: NSRange, id: String)]) {
        self.string = string
        self.spoilers = spoilers
        func isCovered(_ range: NSRange) -> Bool { spoilers.contains { NSIntersectionRange($0, range).length > 0 } }
        for (range, name) in images where isCovered(range) { self.images[range] = name }
        for (range, id) in emojis where isCovered(range) { self.emojis[range] = id }
    }
}

extension LoomParsedSpans {
    public var hidden: LoomHiddenText? {
        hasSpoiler ? LoomHiddenText(string as NSString, spoilers: rich.spoilers, images: rich.images, emojis: rich.emojis) : nil
    }
}
