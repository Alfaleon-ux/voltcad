import Foundation

/// Sliding window over one mains cycle, for RMS, averages and average power.
struct Window: Sendable {
    private var buf: [Double]
    private var idx = 0
    private var count = 0
    private var sum = 0.0
    private var sumSq = 0.0

    init(_ n: Int) { buf = [Double](repeating: 0, count: max(1, n)) }

    mutating func push(_ v: Double) {
        if count == buf.count {
            let old = buf[idx]
            sum -= old
            sumSq -= old * old
        } else {
            count += 1
        }
        buf[idx] = v
        sum += v
        sumSq += v * v
        idx = (idx + 1) % buf.count
    }

    var mean: Double { count == 0 ? 0 : sum / Double(count) }
    var rms: Double { count == 0 ? 0 : max(0, sumSq / Double(count)).squareRoot() }
}

/// Live state of one component.
public struct DevState: Sendable {
    /// Electrical state of each switching pole.
    public var closed: [Bool] = []
    public var energized = false
    /// Timer relay output (drives 15-18 / 15-16).
    public var output = false
    public var tripped = false
    /// Breaker switched off by hand.
    public var off = false
    /// Push button held down.
    public var pressed = false
    /// E-stop pushed in / limit switch actuated.
    public var latched = false
    public var position = 0
    /// Thermal image 0…1 (trips at 1).
    public var heat = 0.0
    public var lit = false
    /// Per-unit speed, negative = reverse.
    public var speed = 0.0
    public var torque = 0.0
    /// Main display value: RMS volts/amps (AC), average (DC), watts, cos φ, kWh, Hz, or motor line current.
    public var reading = 0.0
    /// Extra values: per-phase currents (overload), [P, S, cos φ, Vrms, Irms] (wattmeter), etc.
    public var readings: [Double] = []
    public var energy = 0.0
    var windows: [Window] = []
    var timer = 0.0
    var timer2 = 0.0
    var lastCross = -1.0
    var lastV = 0.0
    var shortWarned = false
}

struct MotorModel {
    let zb: Double
    let iwBase: Double
    let rElems: [Int]
    /// shortcut: single-cage T-equivalent without magnetising branch, per-unit R1 0.03, R2 0.035, X 0.15;
    /// gives ≈6× starting current, ≈2.6× breakdown torque. Upgrade with a magnetising branch if pf matters.
    static let r1 = 0.03, r2 = 0.035, x = 0.15
    /// Inertia constant (s) and load: breakaway 0.3 pu plus fan 0.7·n².
    static let inertia = 0.8, breakaway = 0.3, fan = 0.7
}

/// Runs a project: MNA solve each step, then device logic (breakers, contactors, timers, overloads, motors, meters).
public final class Runtime {
    public var project: Project
    public let netlist: Netlist
    public let sim: Sim
    public private(set) var state: [DevState]
    public private(set) var messages: [String] = []
    let pinNode: [[Int]]
    let compElems: [[Int]]
    let poleElems: [[Int]]
    let head: [Int?]
    let motors: [Int: MotorModel]
    let window: Int
    let hz: Double

    public var time: Double { sim.t }

    public init(_ project: Project) {
        self.project = project
        let nl = Netlist(project)
        netlist = nl
        hz = project.sim.mainsHz
        window = max(1, Int((1 / (hz * project.sim.dt)).rounded()))
        var next = 1
        let netNode: [Int] = nl.nets.map { net in
            if net.ground { return 0 }
            next += 1
            return next - 1
        }
        let pinNodes = nl.pinPoint.map { pts in pts.map { netNode[nl.pointNet[$0]] } }
        pinNode = pinNodes
        var elems: [Elem] = []
        var nb = 0
        var compElems: [[Int]] = []
        var poleElems: [[Int]] = []
        var motors: [Int: MotorModel] = [:]
        func node() -> Int { next += 1; return next - 1 }
        func add(_ e: Elem) -> Int { elems.append(e); return elems.count - 1 }
        func res(_ a: Int, _ b: Int, _ ohms: Double) -> Elem { .r(a: a, b: b, g: 1 / max(ohms, 1e-6)) }
        func vsrc(_ a: Int, _ b: Int, _ w: Wave) -> Int { nb += 1; return add(.v(a: a, b: b, br: nb - 1, w: w)) }

        for (ci, c) in project.components.enumerated() {
            let pin = pinNodes[ci]
            var mine: [Int] = []
            var poles: [Int] = []
            for (a, b) in c.kind.poles { poles.append(add(.r(a: pin[a], b: pin[b], g: 1e-9))) }
            let rated = parseSI(c.value) ?? 24
            switch c.kind {
            case .source3Ph, .source1Ph:
                let phases = c.kind == .source3Ph ? 3 : 1
                let vll = parseSI(c.value) ?? (phases == 3 ? 400 : 230)
                let amp = (phases == 3 ? vll / 3.0.squareRoot() : vll) * 2.0.squareRoot()
                let f = parseHz(c.value) ?? project.sim.mainsHz
                let nPin = pin[phases == 3 ? 3 : 1]
                for k in 0..<phases {
                    let m = node()
                    _ = vsrc(m, nPin, .sine(amp: amp, freq: f, phase: -Double(k) * 2 * .pi / 3))
                    mine.append(add(res(m, pin[k], 0.02))) // source impedance
                }
            case .dcVoltage:
                let m = node()
                _ = vsrc(m, pin[1], Wave.parse(c.value))
                mine.append(add(res(m, pin[0], 0.01)))
            case .dcCurrent: mine.append(add(.i(a: pin[0], b: pin[1], w: Wave.parse(c.value))))
            case .contactorCoil, .timerCoil: mine.append(add(res(pin[0], pin[1], rated / (isAC(c.value) ? 0.05 : 0.1))))
            case .pilotLamp: mine.append(add(res(pin[0], pin[1], rated / 0.05)))
            case .overload: for k in 0..<3 { mine.append(add(res(pin[2 * k], pin[2 * k + 1], 0.005))) }
            case .terminal: mine.append(add(res(pin[0], pin[1], 1e-3)))
            case .voltmeter, .freqMeter: mine.append(add(res(pin[0], pin[1], 1e7)))
            case .ammeter, .clampAmmeter, .wattmeter1Ph, .pfMeter, .kWhMeter: mine.append(vsrc(pin[0], pin[1], .dc(0)))
            case .wattmeter3Ph: for k in 0..<3 { mine.append(vsrc(pin[2 * k], pin[2 * k + 1], .dc(0))) }
            case .motor3Ph, .motorStarDelta:
                let nums = parseAll(c.value)
                let pw = nums.first.flatMap { $0 > 0 ? $0 : nil } ?? 4000
                let vll = nums.count > 1 && nums[1] > 0 ? nums[1] : 400
                let iRated = pw / (3.0.squareRoot() * vll * 0.85 * 0.87)
                let delta = c.kind == .motorStarDelta
                let zb = delta ? vll / (iRated / 3.0.squareRoot()) : vll / 3.0.squareRoot() / iRated
                let l = MotorModel.x * zb / (2 * .pi * project.sim.mainsHz)
                let star = delta ? 0 : node()
                for k in 0..<3 {
                    let mid = node()
                    mine.append(add(res(pin[k], mid, (MotorModel.r1 + MotorModel.r2) * zb)))
                    _ = add(.l(a: mid, b: delta ? pin[k + 4] : star, l: l, v: 0, i: 0))
                }
                motors[ci] = MotorModel(zb: zb, iwBase: delta ? iRated / 3.0.squareRoot() : iRated, rElems: mine)
            case .resistor: mine.append(add(res(pin[0], pin[1], parseSI(c.value) ?? 1e3)))
            case .capacitor: mine.append(add(.c(a: pin[0], b: pin[1], c: parseSI(c.value) ?? 1e-6, v: 0, i: 0)))
            case .inductor: mine.append(add(.l(a: pin[0], b: pin[1], l: parseSI(c.value) ?? 1e-3, v: 0, i: 0)))
            case .diode: mine.append(add(.d(a: pin[0], k: pin[1], isat: 1e-14, n: 1)))
            case .led: mine.append(add(.d(a: pin[0], k: pin[1], isat: 1e-19, n: 2)))
            case .npn: mine.append(add(.q(c: pin[0], b: pin[1], e: pin[2], isat: 1e-14, bf: parseSI(c.value) ?? 100, br: 1)))
            case .nmos:
                let v = parseAll(c.value)
                mine.append(add(.m(d: pin[0], g: pin[1], s: pin[2], k: v.count > 1 ? v[1] : 0.5, vth: v.first ?? 2)))
            case .opAmp:
                nb += 1
                mine.append(add(.op(p: pin[1], n: pin[0], o: pin[2], br: nb - 1, gain: 1e5, vsat: parseSI(c.value) ?? 15)))
            default: break
            }
            compElems.append(mine)
            poleElems.append(poles)
        }
        self.compElems = compElems
        self.poleElems = poleElems
        self.motors = motors
        head = project.components.map { c in
            for h in c.kind.heads {
                if let i = project.components.firstIndex(where: { $0.kind == h && $0.designator == c.designator }) { return i }
            }
            return nil
        }
        sim = Sim(nodes: next, branches: nb, elems: elems, h: project.sim.dt, method: project.sim.method)
        state = project.components.map { c in
            var s = DevState()
            s.position = c.position
            s.closed = [Bool](repeating: false, count: c.kind.poles.count)
            return s
        }
        updateSwitches()
    }

    // MARK: - Operation

    /// Push buttons: held while pressed. Other operable parts: same as `operate`.
    public func press(_ ci: Int) {
        if [.pushNO, .pushNC].contains(project.components[ci].kind) { state[ci].pressed = true } else { operate(ci) }
    }

    public func release(_ ci: Int) { state[ci].pressed = false }

    /// Click: toggle a breaker (or reset it when tripped), latch/unlatch the E-stop, step a selector,
    /// actuate a limit switch, reset an overload.
    public func operate(_ ci: Int) {
        let c = project.components[ci]
        switch c.kind {
        case .mcb1P, .mcb2P, .mcb3P, .mccb3P, .fuse, .rcd:
            if state[ci].tripped {
                state[ci].tripped = false
                state[ci].heat = 0
                state[ci].off = false
                log("\(c.designator) reset")
            } else {
                state[ci].off.toggle()
            }
        case .eStop: state[ci].latched.toggle()
        case .limitSwitch: state[ci].latched.toggle()
        case .selector2: state[ci].position = state[ci].position == 0 ? 1 : 0
        case .selector3: state[ci].position = (state[ci].position + 1) % 3
        case .overload, .overloadNC, .overloadNO:
            let o = c.kind == .overload ? ci : head[ci]
            if let o, state[o].tripped {
                state[o].tripped = false
                state[o].heat = 0
                log("\(c.designator) overload reset")
            }
        default: break
        }
        updateSwitches()
    }

    private func log(_ s: String) {
        messages.append(String(format: "t=%.3f s  ", sim.t) + s)
        if messages.count > 500 { messages.removeFirst(messages.count - 500) }
    }

    // MARK: - Stepping

    private func poleClosed(_ ci: Int, _ k: Int) -> Bool {
        let c = project.components[ci]
        if c.openPoles.contains(k) { return false }
        let s = state[ci]
        let hs = head[ci].map { state[$0] }
        switch c.kind {
        case .mcb1P, .mcb2P, .mcb3P, .mccb3P, .fuse, .rcd: return !s.off && !s.tripped
        case .mainContacts, .auxNO: return hs?.energized ?? false
        case .auxNC: return !(hs?.energized ?? false)
        case .timerNO: return hs?.output ?? false
        case .timerNC: return !(hs?.output ?? false)
        case .overloadNC: return !(hs?.tripped ?? false)
        case .overloadNO: return hs?.tripped ?? false
        case .pushNO: return s.pressed
        case .pushNC: return !s.pressed
        case .eStop: return !s.latched
        case .selector2: return s.position == 1
        case .selector3: return k == 0 ? s.position == 0 : s.position == 2
        case .limitSwitch: return k == 0 ? s.latched : !s.latched
        default: return false
        }
    }

    private func updateSwitches() {
        for ci in project.components.indices {
            for (k, e) in poleElems[ci].enumerated() {
                let closed = poleClosed(ci, k)
                state[ci].closed[k] = closed
                if case let .r(a, b, _) = sim.elems[e] { sim.elems[e] = .r(a: a, b: b, g: closed ? 100 : 1e-9) }
            }
        }
    }

    /// Advance one time step. Returns false only if the solver fails; trips and shorts are logged and the run continues.
    @discardableResult
    public func step() -> Bool {
        updateSwitches()
        do { try sim.step() } catch {
            log("\(error)")
            return false
        }
        postStep()
        return true
    }

    /// Run for `seconds` of simulated time.
    @discardableResult
    public func run(_ seconds: Double) -> Bool {
        let end = sim.t + seconds - sim.h / 2
        while sim.t < end { if !step() { return false } }
        return true
    }

    public func pinVoltage(_ ci: Int, _ pin: Int) -> Double { sim.v(pinNode[ci][pin]) }

    private func ensureWindows(_ ci: Int, _ n: Int) {
        if state[ci].windows.count < n { state[ci].windows = (0..<n).map { _ in Window(window) } }
    }

    private func postStep() {
        let h = sim.h, t = sim.t
        for ci in project.components.indices {
            let c = project.components[ci]
            let rated = parseSI(c.value) ?? 24
            func v(_ p: Int) -> Double { pinVoltage(ci, p) }
            switch c.kind {
            case .mcb1P, .mcb2P, .mcb3P, .mccb3P, .fuse:
                let spec = BreakerSpec(c.value, kind: c.kind)
                ensureWindows(ci, poleElems[ci].count)
                var peak = 0.0, rms = 0.0
                for (k, e) in poleElems[ci].enumerated() {
                    let i = sim.current(e)
                    state[ci].windows[k].push(i)
                    peak = max(peak, abs(i))
                    rms = max(rms, state[ci].windows[k].rms)
                }
                state[ci].reading = rms
                guard !state[ci].tripped && !state[ci].off else { break }
                if peak > spec.magnetic * spec.rated * 2.0.squareRoot() {
                    trip(ci, String(format: "magnetic trip, %.0f A peak (short circuit)", peak))
                } else {
                    let rate = Runtime.breakerHeatRate(ratio: rms / spec.rated, fuse: c.kind == .fuse)
                    state[ci].heat = max(0, state[ci].heat + h * rate)
                    if state[ci].heat >= 1 { trip(ci, String(format: "thermal trip at %.1f A", rms)) }
                }
            case .rcd:
                ensureWindows(ci, 1)
                let residual = sim.current(poleElems[ci][0]) + sim.current(poleElems[ci][1])
                state[ci].windows[0].push(residual)
                state[ci].reading = state[ci].windows[0].rms
                let idn = parseAll(c.value).dropFirst().first ?? 0.03
                if !state[ci].tripped && !state[ci].off && state[ci].reading > 0.75 * idn {
                    trip(ci, String(format: "residual current %.0f mA", state[ci].reading * 1e3))
                }
            case .contactorCoil, .timerCoil:
                ensureWindows(ci, 1)
                state[ci].windows[0].push(v(0) - v(1))
                let rms = state[ci].windows[0].rms
                state[ci].reading = rms
                var s = state[ci]
                // Pull-in ≥85 % after 20 ms, drop-out ≤40 % after 10 ms, on the coil's RMS voltage.
                if !s.energized {
                    s.timer = rms >= 0.85 * rated ? s.timer + h : 0
                    if s.timer >= 0.02 { s.energized = true; s.timer = 0 }
                } else {
                    s.timer = rms <= 0.40 * rated ? s.timer + h : 0
                    if s.timer >= 0.01 { s.energized = false; s.timer = 0 }
                }
                if c.kind == .timerCoil {
                    let delay = parseSeconds(c.value) ?? 3
                    if c.value.lowercased().contains("off") {
                        if s.energized { s.output = true; s.timer2 = 0 } else if s.output { s.timer2 += h; if s.timer2 >= delay { s.output = false } }
                    } else if s.energized {
                        s.timer2 += h
                        s.output = s.timer2 >= delay
                    } else {
                        s.timer2 = 0
                        s.output = false
                    }
                }
                state[ci] = s
            case .overload:
                ensureWindows(ci, 3)
                var rs: [Double] = []
                for k in 0..<3 {
                    state[ci].windows[k].push(sim.current(compElems[ci][k]))
                    rs.append(state[ci].windows[k].rms)
                }
                let mx = rs.max() ?? 0, mn = rs.min() ?? 0
                state[ci].readings = rs
                state[ci].reading = mx
                let setting = parseSI(c.value) ?? 8
                let phaseLoss = mx > 0.5 * setting && mn < 0.1 * mx
                state[ci].heat = max(0, state[ci].heat + h * Runtime.overloadHeatRate(ratio: mx / setting, phaseLoss: phaseLoss))
                if !state[ci].tripped && state[ci].heat >= 1 {
                    state[ci].tripped = true
                    log("\(c.designator) overload tripped" + (phaseLoss ? " (phase loss)" : "") + String(format: " at %.1f A", mx))
                }
            case .pilotLamp:
                ensureWindows(ci, 1)
                state[ci].windows[0].push(v(0) - v(1))
                state[ci].reading = state[ci].windows[0].rms
                state[ci].lit = state[ci].reading >= 0.8 * rated
            case .led:
                let i = sim.current(compElems[ci][0])
                state[ci].reading = i
                state[ci].lit = i > 1e-3
            case .voltmeter, .ammeter, .clampAmmeter:
                ensureWindows(ci, 1)
                let x = c.kind == .voltmeter ? v(0) - v(1) : sim.current(compElems[ci][0])
                state[ci].windows[0].push(x)
                state[ci].reading = c.value.uppercased().contains("DC") ? state[ci].windows[0].mean : state[ci].windows[0].rms
            case .freqMeter:
                let x = v(0) - v(1)
                if state[ci].lastV < 0 && x >= 0 {
                    if state[ci].lastCross >= 0 { state[ci].reading = 1 / (t - state[ci].lastCross) }
                    state[ci].lastCross = t
                }
                state[ci].lastV = x
            case .wattmeter1Ph, .pfMeter, .kWhMeter, .wattmeter3Ph:
                let phases = c.kind == .wattmeter3Ph ? 3 : 1
                let nPin = c.kind == .wattmeter3Ph ? 6 : 2
                ensureWindows(ci, 3 * phases)
                var p = 0.0, sApp = 0.0, per: [Double] = []
                for k in 0..<phases {
                    let vv = v(phases == 3 ? 2 * k : 0) - v(nPin)
                    let i = sim.current(compElems[ci][k])
                    state[ci].windows[3 * k].push(vv)
                    state[ci].windows[3 * k + 1].push(i)
                    state[ci].windows[3 * k + 2].push(vv * i)
                    state[ci].energy += vv * i * h
                    let pk = state[ci].windows[3 * k + 2].mean
                    per.append(pk)
                    p += pk
                    sApp += state[ci].windows[3 * k].rms * state[ci].windows[3 * k + 1].rms
                }
                let pf = sApp > 1e-9 ? p / sApp : 0
                state[ci].readings = per + [p, sApp, pf]
                switch c.kind {
                case .pfMeter: state[ci].reading = pf
                case .kWhMeter: state[ci].reading = state[ci].energy / 3.6e6
                default: state[ci].reading = p
                }
            case .source3Ph, .source1Ph, .dcVoltage:
                let worst = compElems[ci].map { abs(sim.current($0)) }.max() ?? 0
                if worst > 5000 && !state[ci].shortWarned {
                    state[ci].shortWarned = true
                    log(String(format: "Short-circuit current %.1f kA from %@", worst / 1000, c.designator))
                } else if worst < 100 {
                    state[ci].shortWarned = false
                }
            default: break
            }
        }
        for (ci, m) in motors { motorStep(ci, m) }
    }

    private func trip(_ ci: Int, _ why: String) {
        state[ci].tripped = true
        log("\(project.components[ci].designator) tripped: \(why)")
    }

    /// Breaker thermal release: no trip at 1.13×In, 1.45×In trips in ≈60 s (IEC 60898 1 h, scaled for the demo).
    /// A fuse (gG) melts from 1.25×In, ≈5 s at 2×In.
    public static func breakerHeatRate(ratio r: Double, fuse: Bool) -> Double {
        let (thr, k) = fuse ? (1.25, 12.2) : (1.13, 49.5)
        return r > thr ? (r * r - thr * thr) / k : -1.0 / 300
    }

    /// Class 10 overload: no trip at 1.05×, ≈7 s at 7.2×; phase loss trips three times faster.
    public static func overloadHeatRate(ratio r: Double, phaseLoss: Bool) -> Double {
        var rate = r > 1.05 ? (r * r - 1.1025) / 355 : -1.0 / 120
        if phaseLoss { rate = max(rate, 0.02) * 3 }
        return rate
    }

    /// Slip-based induction motor: sequence currents → torque, so it reverses with phase order and makes no
    /// torque on two phases (it stalls and draws locked-rotor current).
    private func motorStep(_ ci: Int, _ m: MotorModel) {
        ensureWindows(ci, 7)
        var s = state[ci]
        let i = m.rElems.map { sim.current($0) }
        var rms = 0.0
        for k in 0..<3 { s.windows[k].push(i[k]); rms = max(rms, s.windows[k].rms) }
        let re = 2.0 / 3.0 * (i[0] - (i[1] + i[2]) / 2), im = (i[1] - i[2]) / 3.0.squareRoot()
        let th = 2 * Double.pi * hz * sim.t
        let (c, sn) = (cos(th), sin(th))
        s.windows[3].push(re * c + im * sn)
        s.windows[4].push(im * c - re * sn)
        s.windows[5].push(re * c - im * sn)
        s.windows[6].push(im * c + re * sn)
        let scale = 1 / (2.0.squareRoot() * m.iwBase)
        let ip = hypot(s.windows[3].mean, s.windows[4].mean) * scale
        let ineg = hypot(s.windows[5].mean, s.windows[6].mean) * scale
        func clampSlip(_ x: Double) -> Double { x < 0 ? min(x, -0.002) : max(x, 0.002) }
        var n = s.speed
        let torque = ip * ip * MotorModel.r2 / clampSlip(1 - n) - ineg * ineg * MotorModel.r2 / clampSlip(1 + n)
        let h = sim.h
        if abs(n) < 1e-3 {
            n = abs(torque) <= MotorModel.breakaway ? 0 : n + h * (torque - MotorModel.breakaway * (torque > 0 ? 1 : -1)) / MotorModel.inertia
        } else {
            let load = MotorModel.breakaway * (n > 0 ? 1 : -1) + MotorModel.fan * n * abs(n)
            let next = n + h * (torque - load) / MotorModel.inertia
            n = next * n < 0 ? 0 : next
        }
        s.speed = n
        s.torque = torque
        s.reading = rms
        state[ci] = s
        // Winding impedance follows the slip of the dominant rotating field.
        let slip = ip > 1.01 * ineg ? 1 - n : ineg > 1.01 * ip ? 1 + n : 1 - abs(n)
        let r = (MotorModel.r1 + MotorModel.r2 / abs(clampSlip(slip))) * m.zb
        for e in m.rElems {
            if case let .r(a, b, _) = sim.elems[e] { sim.elems[e] = .r(a: a, b: b, g: 1 / r) }
        }
    }
}
