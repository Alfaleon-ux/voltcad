import Foundation

/// First number in `s` with an optional SI suffix (p n u µ m k M G): "10k", "24VDC", "C16", "500ms".
public func parseSI(_ s: String) -> Double? {
    let b = Array(s)
    var i = 0
    while i < b.count {
        let c = b[i]
        if c.isASCII && c.isNumber || (c == "." && i + 1 < b.count && b[i + 1].isASCII && b[i + 1].isNumber) {
            let neg = i > 0 && b[i - 1] == "-"
            let start = i
            while i < b.count && (b[i].isASCII && b[i].isNumber || b[i] == ".") { i += 1 }
            guard var v = Double(String(b[start..<i])) else { return nil }
            if neg { v = -v }
            let mult: Double
            switch i < b.count ? b[i] : " " {
            case "p": mult = 1e-12
            case "n": mult = 1e-9
            case "u", "µ", "μ": mult = 1e-6
            case "m": mult = 1e-3
            case "k", "K": mult = 1e3
            case "M": mult = 1e6
            case "G": mult = 1e9
            default: mult = 1
            }
            return v * mult
        }
        i += 1
    }
    return nil
}

/// Every number in a multi-parameter value ("PULSE 0 5 0 10m", "40A 30mA").
public func parseAll(_ s: String) -> [Double] {
    s.split(whereSeparator: { $0 == " " || $0 == "," }).compactMap { parseSI(String($0)) }
}

/// Frequency from a token ending in "Hz".
public func parseHz(_ s: String) -> Double? {
    s.split(separator: " ").first { $0.lowercased().hasSuffix("hz") }.flatMap { parseSI(String($0)) }
}

/// Time from a token ending in "s" ("3s", "500ms").
public func parseSeconds(_ s: String) -> Double? {
    s.split(separator: " ").first { t in
        let l = t.lowercased()
        return l.hasSuffix("s") && !l.hasSuffix("hz") && l.contains(where: \.isNumber)
    }.flatMap { parseSI(String($0)) }
}

/// AC coil or meter per its rating text ("230VAC" vs "24VDC").
public func isAC(_ s: String) -> Bool {
    let u = s.uppercased()
    return u.contains("AC") && !u.contains("DC")
}

/// Breaker rating and magnetic trip multiple from "C16", "16A C", "B10", "63A" (MCCB).
public struct BreakerSpec: Equatable, Sendable {
    public let rated: Double
    /// Instant (magnetic) trip at this multiple of the rating: B 3–5×, C 5–10×, D 10–20×.
    public let magnetic: Double
    public let curve: Character

    public init(_ value: String, kind: Kind) {
        rated = parseSI(value).flatMap { $0 > 0 ? $0 : nil } ?? 16
        var curve: Character = kind == .mccb3P ? "M" : "C"
        for t in value.uppercased().split(separator: " ") {
            if let f = t.first, "BCD".contains(f), t.count == 1 || t.dropFirst().first?.isNumber == true { curve = f }
        }
        self.curve = curve
        switch curve {
        case "B": magnetic = 4
        case "D": magnetic = 15
        case "M": magnetic = 10
        default: magnetic = kind == .fuse ? 10 : 7.5
        }
    }
}
