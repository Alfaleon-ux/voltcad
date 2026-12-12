import Foundation
import Testing
@testable import VoltCADCore

@Suite struct SolverTests {
    @Test func dcDivider() throws {
        let s = Sim(nodes: 3, branches: 1, elems: [.v(a: 1, b: 0, br: 0, w: .dc(10)), .r(a: 1, b: 2, g: 1e-3), .r(a: 2, b: 0, g: 1e-3)], h: 1e-4, method: .backwardEuler)
        try s.dcOperatingPoint()
        #expect(abs(s.v(2) - 5) < 1e-3)
    }

    @Test(arguments: [VoltCADCore.Method.backwardEuler, .trapezoidal])
    func rcChargesToOneTau(method: VoltCADCore.Method) throws {
        let s = Sim(nodes: 3, branches: 1, elems: [.v(a: 1, b: 0, br: 0, w: .dc(5)), .r(a: 1, b: 2, g: 1e-3), .c(a: 2, b: 0, c: 1e-6, v: 0, i: 0)], h: 1e-6, method: method)
        for _ in 0..<1000 { try s.step() }
        #expect(abs(s.v(2) - 5 * (1 - exp(-1.0))) < 0.02)
    }

    @Test func diodeDrop() throws {
        let s = Sim(nodes: 3, branches: 1, elems: [.v(a: 1, b: 0, br: 0, w: .dc(5)), .r(a: 1, b: 2, g: 1e-3), .d(a: 2, k: 0, isat: 1e-14, n: 1)], h: 1e-4, method: .backwardEuler)
        try s.dcOperatingPoint()
        #expect(s.v(2) > 0.55 && s.v(2) < 0.75)
    }

    @Test func opAmpFollower() throws {
        let s = Sim(nodes: 3, branches: 2, elems: [.v(a: 1, b: 0, br: 0, w: .dc(3)), .op(p: 1, n: 2, o: 2, br: 1, gain: 1e5, vsat: 15), .r(a: 2, b: 0, g: 1e-3)], h: 1e-4, method: .backwardEuler)
        try s.dcOperatingPoint()
        #expect(abs(s.v(2) - 3) < 0.01)
    }

    @Test func waves() {
        #expect(Wave.parse("PULSE 0 5 0 10m").at(0.002) == 5)
        #expect(Wave.parse("PULSE 0 5 0 10m").at(0.007) == 0)
        #expect(Wave.parse("STEP 5 1m").at(0.0005) == 0)
        #expect(abs(Wave.parse("AC 230V 50Hz").at(0.005) - 230 * 2.0.squareRoot()) < 1e-6)
    }
}

@Suite struct ProtectionCurveTests {
    func tripTime(_ rate: (Double) -> Double, ratio: Double, limit: Double) -> Double? {
        var heat = 0.0, t = 0.0
        let h = 0.01
        while t < limit {
            heat = max(0, heat + h * rate(ratio))
            t += h
            if heat >= 1 { return t }
        }
        return nil
    }

    /// Section 4.5: class 10 trips in 4–10 s at 7.2× and not at 1.05×; phase loss trips faster.
    @Test func overloadClass10() {
        let t72 = tripTime({ Runtime.overloadHeatRate(ratio: $0, phaseLoss: false) }, ratio: 7.2, limit: 60)!
        #expect((4...10).contains(t72))
        #expect(tripTime({ Runtime.overloadHeatRate(ratio: $0, phaseLoss: false) }, ratio: 1.05, limit: 7200) == nil)
        let t3 = tripTime({ Runtime.overloadHeatRate(ratio: $0, phaseLoss: false) }, ratio: 3, limit: 600)!
        let t3loss = tripTime({ Runtime.overloadHeatRate(ratio: $0, phaseLoss: true) }, ratio: 3, limit: 600)!
        #expect(t3loss < t3 / 2)
    }

    /// Section 4.3: MCB thermal release — no trip at 1.13×In, trips at 1.45×In (scaled from 1 h).
    @Test func breakerThermal() {
        #expect(tripTime({ Runtime.breakerHeatRate(ratio: $0, fuse: false) }, ratio: 1.13, limit: 7200) == nil)
        let t145 = tripTime({ Runtime.breakerHeatRate(ratio: $0, fuse: false) }, ratio: 1.45, limit: 3600)!
        #expect(t145 < 3600)
        #expect(tripTime({ Runtime.breakerHeatRate(ratio: $0, fuse: true) }, ratio: 2, limit: 60)! < 10)
    }
}
