import Foundation

public struct PinRef: Hashable, Sendable {
    public let comp: Int
    public let pin: Int
}

public struct Seg: Sendable {
    public let a: Int
    public let b: Int
    public let wire: Int
}

public struct Net: Sendable {
    /// Label from a wire, "PE" for earth, else an automatic wire number.
    public var name: String
    public var pins: [PinRef] = []
    public var wires: [Int] = []
    public var ground = false
}

/// Connectivity from geometry: pins and wire vertices that coincide are joined, a point lying on a wire
/// splits it (T-junction); crossing wires without a shared point stay apart.
public struct Netlist: Sendable {
    public private(set) var points: [Pt] = []
    public private(set) var pinPoint: [[Int]] = []
    public private(set) var segs: [Seg] = []
    public private(set) var pointNet: [Int] = []
    public private(set) var nets: [Net] = []
    public private(set) var junctions: [Pt] = []
    public private(set) var dangling: [Pt] = []

    private struct Key: Hashable { let x: Int; let y: Int }

    public init(_ p: Project) {
        var index: [Key: Int] = [:]
        func id(_ q: Pt) -> Int {
            let k = Key(x: Int((q.x * 2).rounded()), y: Int((q.y * 2).rounded()))
            if let i = index[k] { return i }
            points.append(q)
            index[k] = points.count - 1
            return points.count - 1
        }
        pinPoint = p.components.map { c in (0..<c.pinCount).map { id(c.pinPos($0)) } }
        for w in p.wires { for q in w.points { _ = id(q) } }

        for (wi, w) in p.wires.enumerated() where w.points.count >= 2 {
            for k in 0..<(w.points.count - 1) {
                let (a, b) = (w.points[k], w.points[k + 1])
                let dx = b.x - a.x, dy = b.y - a.y
                let len2 = dx * dx + dy * dy
                guard len2 > 1e-9 else { continue }
                var on: [(Double, Int)] = []
                for (i, q) in points.enumerated() {
                    let t = ((q.x - a.x) * dx + (q.y - a.y) * dy) / len2
                    guard t >= -1e-6 && t <= 1 + 1e-6 else { continue }
                    let ex = a.x + dx * t - q.x, ey = a.y + dy * t - q.y
                    if ex * ex + ey * ey < 0.25 { on.append((t, i)) }
                }
                on.sort { $0.0 < $1.0 }
                for j in 0..<max(0, on.count - 1) where on[j].1 != on[j + 1].1 {
                    segs.append(Seg(a: on[j].1, b: on[j + 1].1, wire: wi))
                }
            }
        }

        // Union-find over segments.
        var parent = Array(0..<points.count)
        func find(_ i: Int) -> Int {
            var i = i
            while parent[i] != i { parent[i] = parent[parent[i]]; i = parent[i] }
            return i
        }
        for s in segs { parent[find(s.a)] = find(s.b) }

        var degree = [Int](repeating: 0, count: points.count)
        for s in segs { degree[s.a] += 1; degree[s.b] += 1 }
        for pp in pinPoint { for i in pp { degree[i] += 1 } }
        let onWire = Set(segs.flatMap { [$0.a, $0.b] })
        junctions = points.indices.filter { degree[$0] >= 3 && onWire.contains($0) }.map { points[$0] }
        for w in p.wires {
            for q in [w.points.first, w.points.last].compactMap({ $0 }) where degree[id(q)] <= 1 { dangling.append(q) }
        }

        // Group into nets, ordered by first pin, then name them.
        var groups: [Int: Net] = [:]
        var order: [Int] = []
        func net(_ root: Int) -> Int {
            if groups[root] == nil { groups[root] = Net(name: ""); order.append(root) }
            return root
        }
        for (ci, pp) in pinPoint.enumerated() {
            for (pi, pt) in pp.enumerated() {
                let r = net(find(pt))
                groups[r]!.pins.append(PinRef(comp: ci, pin: pi))
                if p.components[ci].kind == .ground { groups[r]!.ground = true }
            }
        }
        for s in segs {
            let r = net(find(s.a))
            if !groups[r]!.wires.contains(s.wire) { groups[r]!.wires.append(s.wire) }
            if groups[r]!.name.isEmpty && !p.wires[s.wire].net.isEmpty { groups[r]!.name = p.wires[s.wire].net }
        }
        var auto = 0
        var netOfRoot: [Int: Int] = [:]
        for r in order {
            var n = groups[r]!
            if n.name.isEmpty {
                if n.ground { n.name = "PE" } else { auto += 1; n.name = "\(auto)" }
            }
            netOfRoot[r] = nets.count
            nets.append(n)
        }
        pointNet = points.indices.map { netOfRoot[find($0)] ?? -1 }
    }

    public func pinNet(_ comp: Int, _ pin: Int) -> Int? {
        guard comp < pinPoint.count, pin < pinPoint[comp].count else { return nil }
        let n = pointNet[pinPoint[comp][pin]]
        return n >= 0 ? n : nil
    }

    public func pinNetName(_ comp: Int, _ pin: Int) -> String {
        pinNet(comp, pin).map { nets[$0].name } ?? "?"
    }

    /// Text netlist: nets with their pins, then components with their nets.
    public func report(_ p: Project) -> String {
        var s = "* NETS\n"
        for n in nets {
            s += n.name.padding(toLength: 8, withPad: " ", startingAt: 0) + " " + n.pins.map { "\(p.components[$0.comp].designator).\(p.components[$0.comp].pinLabel($0.pin))" }.joined(separator: " ") + "\n"
        }
        s += "\n* COMPONENTS\n"
        for (ci, c) in p.components.enumerated() {
            s += "\(c.designator) \(c.kind.info.name) [\(c.value)] " + (0..<c.pinCount).map { "\(c.pinLabel($0))=\(pinNetName(ci, $0))" }.joined(separator: " ") + "\n"
        }
        return s
    }
}

// MARK: - Electrical Rules Check

public enum IssueLevel: Sendable { case error, warning }

public struct Issue: Sendable, CustomStringConvertible {
    public let level: IssueLevel
    public let message: String
    public let comp: Int?
    public var description: String { (level == .error ? "error: " : "warning: ") + message }
}

extension Netlist {
    public func erc(_ p: Project) -> [Issue] {
        var out: [Issue] = []
        let cs = p.components
        for (ci, c) in cs.enumerated() {
            // Unconnected pins (PE pins are reported as missing PE below).
            for i in 0..<c.pinCount where i != c.kind.pePin {
                if let n = pinNet(ci, i), nets[n].pins.count == 1, !(c.kind == .ground && !nets[n].wires.isEmpty) {
                    out.append(Issue(level: .error, message: "Unconnected pin \(c.designator).\(c.pinLabel(i))", comp: ci))
                }
            }
            if let pe = c.kind.pePin, !(pinNet(ci, pe).map { nets[$0].ground } ?? false) {
                out.append(Issue(level: .error, message: "Missing PE: \(c.designator).PE is not bonded to protective earth", comp: ci))
            }
            // Shorts between phases / poles of a source (N–PE bonding is allowed).
            let sourcePins: [Int]
            switch c.kind {
            case .source3Ph: sourcePins = [0, 1, 2, 3, 4]
            case .source1Ph: sourcePins = [0, 1, 2]
            case .dcVoltage: sourcePins = [0, 1]
            default: sourcePins = []
            }
            for a in sourcePins {
                for b in sourcePins where b > a {
                    let nOK = c.pinLabel(a) == "N" && c.pinLabel(b) == "PE"
                    if !nOK, let na = pinNet(ci, a), na == pinNet(ci, b) {
                        out.append(Issue(level: .error, message: "Short circuit: \(c.designator) \(c.pinLabel(a))–\(c.pinLabel(b)) on one net", comp: ci))
                    }
                }
            }
            // Device cross-checks.
            if !c.kind.heads.isEmpty && !cs.contains(where: { c.kind.heads.contains($0.kind) && $0.designator == c.designator }) {
                out.append(Issue(level: .warning, message: "Contact \(c.designator) (\(c.kind.info.name)) has no coil or relay with that designator", comp: ci))
            }
            if c.kind == .contactorCoil || c.kind == .timerCoil,
               !cs.contains(where: { $0.designator == c.designator && $0.kind.heads.contains(c.kind) }) {
                out.append(Issue(level: .warning, message: "Coil \(c.designator) has no contacts", comp: ci))
            }
            let dup = cs.prefix(ci).contains { k in
                k.designator == c.designator && c.kind != .ground && k.kind != .ground
                    && (!(k.kind.isDeviceSymbol && c.kind.isDeviceSymbol) || (k.kind.isDeviceHead && c.kind.isDeviceHead))
            }
            if dup { out.append(Issue(level: .error, message: "Duplicate designator \(c.designator)", comp: ci)) }
        }
        for q in dangling {
            out.append(Issue(level: .warning, message: "Dangling wire end at (\(Int(q.x)), \(Int(q.y)))", comp: nil))
        }
        if cs.contains(where: { $0.kind.info.category == .electronics || $0.kind == .dcVoltage }) && !nets.contains(where: \.ground) {
            out.append(Issue(level: .warning, message: "No ground symbol: floating nets are tied to 0 V through 1 GΩ", comp: nil))
        }
        return out
    }
}
