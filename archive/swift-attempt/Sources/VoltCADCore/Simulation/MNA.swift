import Foundation

/// Source waveform.
public enum Wave: Sendable {
    case dc(Double)
    case sine(amp: Double, freq: Double, phase: Double)
    /// Square wave v1→v2 after `delay`, 50 % duty; period 0 = single step.
    case pulse(v1: Double, v2: Double, delay: Double, period: Double)

    public func at(_ t: Double) -> Double {
        switch self {
        case .dc(let v): return v
        case let .sine(amp, freq, phase): return amp * sin(2 * .pi * freq * t + phase)
        case let .pulse(v1, v2, delay, period):
            if t < delay { return v1 }
            if period <= 0 || (t - delay).truncatingRemainder(dividingBy: period) < period / 2 { return v2 }
            return v1
        }
    }

    /// Parse a source value: "24V", "PULSE 0 5 0 10m", "STEP 5 1m", "SINE 5 1k", "AC 230V 50Hz".
    public static func parse(_ value: String) -> Wave {
        let up = value.trimmingCharacters(in: .whitespaces).uppercased()
        let n = parseAll(value)
        func at(_ i: Int, _ d: Double) -> Double { i < n.count ? n[i] : d }
        if up.hasPrefix("PULSE") { return .pulse(v1: at(0, 0), v2: at(1, 5), delay: at(2, 0), period: at(3, 0.01)) }
        if up.hasPrefix("STEP") { return .pulse(v1: 0, v2: at(0, 5), delay: at(1, 0), period: 0) }
        if up.hasPrefix("SINE") { return .sine(amp: at(0, 1), freq: at(1, 1e3), phase: 0) }
        if up.hasPrefix("AC") { return .sine(amp: at(0, 230) * 2.0.squareRoot(), freq: parseHz(value) ?? 50, phase: 0) }
        return .dc(parseSI(value) ?? 0)
    }
}

/// Circuit element. Node 0 is ground; `br` indexes extra branch-current unknowns.
public enum Elem: Sendable {
    case r(a: Int, b: Int, g: Double)
    case c(a: Int, b: Int, c: Double, v: Double, i: Double)
    case l(a: Int, b: Int, l: Double, v: Double, i: Double)
    case v(a: Int, b: Int, br: Int, w: Wave)
    /// Pushes current out of `a` into the circuit.
    case i(a: Int, b: Int, w: Wave)
    case d(a: Int, k: Int, isat: Double, n: Double)
    case q(c: Int, b: Int, e: Int, isat: Double, bf: Double, br: Double)
    case m(d: Int, g: Int, s: Int, k: Double, vth: Double)
    case op(p: Int, n: Int, o: Int, br: Int, gain: Double, vsat: Double)

    var terminals: [Int] {
        switch self {
        case let .d(a, k, _, _): return [a, k]
        case let .q(c, b, e, _, _, _): return [c, b, e]
        case let .m(d, g, s, _, _): return [d, g, s]
        default: return []
        }
    }

    var isNonlinear: Bool {
        switch self {
        case .d, .q, .m, .op: return true
        default: return false
        }
    }

    /// Current from each terminal node into a nonlinear device.
    func nonlinear(_ v: [Double]) -> [Double] {
        let vt = 0.025852
        func lexp(_ x: Double) -> Double { x > 40 ? exp(40) * (1 + x - 40) : exp(x) }
        switch self {
        case let .d(_, _, isat, n):
            let vd = v[0] - v[1]
            let i = isat * (lexp(vd / (n * vt)) - 1) + 1e-12 * vd
            return [i, -i]
        case let .q(_, _, _, isat, bf, br):
            let ef = lexp((v[1] - v[2]) / vt), er = lexp((v[1] - v[0]) / vt)
            let ic = isat * (ef - er) - isat / br * (er - 1) + 1e-12 * (v[0] - v[2])
            let ib = isat / bf * (ef - 1) + isat / br * (er - 1)
            return [ic, ib, -(ic + ib)]
        case let .m(_, _, _, k, vth):
            var (vd, vs) = (v[0], v[2])
            let flip = vd < vs
            if flip { swap(&vd, &vs) }
            let x = (v[1] - vs - vth) / 0.02
            let vov = 0.02 * (x > 30 ? x : log1p(exp(x)))
            let vds = vd - vs
            var id = vds < vov ? k * (vov * vds - vds * vds / 2) : k / 2 * vov * vov * (1 + 0.01 * (vds - vov))
            id += 1e-12 * vds
            if flip { id = -id }
            return [id, 0, -id]
        default: return []
        }
    }
}

public enum SimError: Error, CustomStringConvertible {
    case singular(Double), diverged(Double)
    public var description: String {
        switch self {
        case .singular(let t): return String(format: "Singular circuit matrix at t = %.4f s", t)
        case .diverged(let t): return String(format: "Solver diverged at t = %.4f s", t)
        }
    }
}

/// Modified Nodal Analysis: DC operating point and fixed-step transient (Backward Euler / Trapezoidal),
/// Newton–Raphson for nonlinear devices.
public final class Sim {
    public let n: Int
    public let nb: Int
    public var elems: [Elem]
    public private(set) var x: [Double]
    public private(set) var t = 0.0
    public let h: Double
    public let method: Method
    private let nonlinear: Bool
    static let gmin = 1e-9

    public init(nodes: Int, branches: Int, elems: [Elem], h: Double, method: Method) {
        n = nodes
        nb = branches
        self.elems = elems
        self.h = h
        self.method = method
        x = [Double](repeating: 0, count: nodes - 1 + branches)
        nonlinear = elems.contains { $0.isNonlinear }
    }

    public func v(_ node: Int) -> Double { node == 0 ? 0 : x[node - 1] }
    private static func vx(_ x: [Double], _ node: Int) -> Double { node == 0 ? 0 : x[node - 1] }

    /// Current through element `e` from its first terminal to its second (branch current for sources).
    public func current(_ e: Int) -> Double {
        switch elems[e] {
        case let .r(a, b, g): return g * (v(a) - v(b))
        case let .c(_, _, _, _, i), let .l(_, _, _, _, i): return i
        case let .v(_, _, br, _), let .op(_, _, _, br, _, _): return x[n - 1 + br]
        case let .i(_, _, w): return -w.at(t)
        default: return elems[e].nonlinear(elems[e].terminals.map(v)).first ?? 0
        }
    }

    private func companion(_ e: Elem, dc: Bool) -> (g: Double, i0: Double) {
        let trap = method == .trapezoidal
        switch e {
        case let .c(_, _, c, v, i):
            if dc { return (0, 0) }
            if trap { let g = 2 * c / h; return (g, -g * v - i) }
            return (c / h, -c / h * v)
        case let .l(_, _, l, v, i):
            if dc { return (1e3, 0) }
            if trap { let g = h / (2 * l); return (g, i + g * v) }
            return (h / l, i)
        default: return (0, 0)
        }
    }

    private func solve(dc: Bool) throws {
        let nn = n - 1, m = nn + nb
        var xs = x
        for _ in 0..<100 {
            var a = [Double](repeating: 0, count: m * m)
            var z = [Double](repeating: 0, count: m)
            func g(_ p: Int, _ q: Int, _ val: Double) {
                if p > 0 { a[(p - 1) * m + p - 1] += val }
                if q > 0 { a[(q - 1) * m + q - 1] += val }
                if p > 0 && q > 0 { a[(p - 1) * m + q - 1] -= val; a[(q - 1) * m + p - 1] -= val }
            }
            // Current `i` leaving node p through the element into node q.
            func cur(_ p: Int, _ q: Int, _ i: Double) {
                if p > 0 { z[p - 1] -= i }
                if q > 0 { z[q - 1] += i }
            }
            for e in elems {
                switch e {
                case let .r(p, q, gg): g(p, q, gg)
                case let .c(p, q, _, _, _), let .l(p, q, _, _, _):
                    let (gg, i0) = companion(e, dc: dc)
                    g(p, q, gg)
                    cur(p, q, i0)
                case let .v(p, q, br, w):
                    let r = nn + br
                    if p > 0 { a[(p - 1) * m + r] += 1; a[r * m + p - 1] += 1 }
                    if q > 0 { a[(q - 1) * m + r] -= 1; a[r * m + q - 1] -= 1 }
                    z[r] = w.at(t)
                case let .i(p, q, w): cur(p, q, -w.at(t))
                case let .op(p, nIn, o, br, gain, vsat):
                    let r = nn + br
                    if o > 0 { a[(o - 1) * m + r] += 1; a[r * m + o - 1] += 1 }
                    let d0 = Sim.vx(xs, p) - Sim.vx(xs, nIn)
                    let th = tanh(gain * d0 / vsat)
                    let fp = gain * (1 - th * th)
                    if p > 0 { a[r * m + p - 1] -= fp }
                    if nIn > 0 { a[r * m + nIn - 1] += fp }
                    z[r] = vsat * th - fp * d0
                default:
                    let nodes = e.terminals
                    let v0 = nodes.map { Sim.vx(xs, $0) }
                    let f0 = e.nonlinear(v0)
                    var jac = [[Double]](repeating: [Double](repeating: 0, count: nodes.count), count: nodes.count)
                    for j in nodes.indices {
                        var vj = v0
                        vj[j] += 1e-6
                        let fj = e.nonlinear(vj)
                        for i in nodes.indices { jac[i][j] = (fj[i] - f0[i]) / 1e-6 }
                    }
                    for i in nodes.indices where nodes[i] > 0 {
                        let r = nodes[i] - 1
                        var rhs = -f0[i]
                        for j in nodes.indices {
                            rhs += jac[i][j] * v0[j]
                            if nodes[j] > 0 { a[r * m + nodes[j] - 1] += jac[i][j] }
                        }
                        z[r] += rhs
                    }
                }
            }
            for i in 0..<nn { a[i * m + i] += Sim.gmin }
            guard Sim.luSolve(&a, &z, m) else { throw SimError.singular(t) }
            var delta = 0.0, big = 0.0
            for i in 0..<m { delta = max(delta, abs(z[i] - xs[i])); big = max(big, abs(z[i])) }
            xs = z
            if !nonlinear || delta < 1e-6 + 1e-6 * big { break }
        }
        guard xs.allSatisfy(\.isFinite) else { throw SimError.diverged(t) }
        x = xs
        for k in elems.indices {
            switch elems[k] {
            case let .c(a, b, c, _, _):
                let vv = v(a) - v(b)
                let (gg, i0) = companion(elems[k], dc: dc)
                elems[k] = .c(a: a, b: b, c: c, v: vv, i: gg * vv + i0)
            case let .l(a, b, l, _, _):
                let vv = v(a) - v(b)
                let (gg, i0) = companion(elems[k], dc: dc)
                elems[k] = .l(a: a, b: b, l: l, v: vv, i: gg * vv + i0)
            default: break
            }
        }
    }

    public func step() throws {
        t += h
        try solve(dc: false)
    }

    public func dcOperatingPoint() throws { try solve(dc: true) }

    /// Gaussian elimination with partial pivoting; solution left in `b`.
    static func luSolve(_ a: inout [Double], _ b: inout [Double], _ m: Int) -> Bool {
        for col in 0..<m {
            var piv = col
            var best = abs(a[col * m + col])
            for r in (col + 1)..<max(col + 1, m) where abs(a[r * m + col]) > best { best = abs(a[r * m + col]); piv = r }
            if best < 1e-300 { return false }
            if piv != col {
                for k in 0..<m { a.swapAt(col * m + k, piv * m + k) }
                b.swapAt(col, piv)
            }
            let d = a[col * m + col]
            for r in (col + 1)..<max(col + 1, m) {
                let f = a[r * m + col] / d
                if f == 0 { continue }
                for k in col..<m { a[r * m + k] -= f * a[col * m + k] }
                b[r] -= f * b[col]
            }
        }
        for r in stride(from: m - 1, through: 0, by: -1) {
            var s = b[r]
            for k in (r + 1)..<max(r + 1, m) { s -= a[r * m + k] * b[k] }
            b[r] = s / a[r * m + r]
        }
        return true
    }
}
