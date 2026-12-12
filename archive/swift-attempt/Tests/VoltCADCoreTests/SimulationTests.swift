import Testing
@testable import VoltCADCore

/// Section 7 acceptance checks that need no screen, plus the section 4 behaviours.
@Suite struct DOLTests {
    let p = Examples.dol()
    func i(_ d: String, _ k: Kind) -> Int { p.index(d, k)! }

    func started() -> Runtime {
        let rt = Runtime(p)
        rt.run(0.05)
        rt.press(i("S2", .pushNO))
        rt.run(0.1)
        rt.release(i("S2", .pushNO))
        return rt
    }

    @Test func startStopAndEStop() {
        let coil = i("K1", .contactorCoil), start = i("S2", .pushNO), stop = i("S1", .pushNC), estop = i("S0", .eStop)
        let rt = started()
        rt.run(0.2)
        #expect(rt.state[coil].energized, "Start latches K1 through the seal-in contact")
        rt.press(stop); rt.run(0.1); rt.release(stop); rt.run(0.1)
        #expect(!rt.state[coil].energized, "Stop drops K1")
        rt.press(start); rt.run(0.1); rt.release(start); rt.run(0.1)
        #expect(rt.state[coil].energized)
        rt.operate(estop) // push the mushroom head in: it latches
        rt.run(0.1)
        #expect(!rt.state[coil].energized, "E-stop drops K1")
        rt.press(start); rt.run(0.1); rt.release(start); rt.run(0.1)
        #expect(!rt.state[coil].energized, "stays off while the E-stop is latched")
        rt.operate(estop) // reset
        rt.run(0.1)
        #expect(!rt.state[coil].energized, "reset alone does not restart")
        rt.press(start); rt.run(0.1); rt.release(start); rt.run(0.1)
        #expect(rt.state[coil].energized)
    }

    @Test func contactorPickupDelay() {
        let rt = Runtime(p)
        rt.run(0.05)
        rt.press(i("S2", .pushNO))
        let t0 = rt.time
        while !rt.state[i("K1", .contactorCoil)].energized && rt.time < t0 + 0.2 { rt.step() }
        let delay = rt.time - t0
        #expect(delay >= 0.015 && delay <= 0.06, "pickup took \(delay) s")
    }

    /// Ammeter 7–9 A RMS at full speed and steady (not a swinging sine); voltmeter L-N ≈ 230 V; lamps; wattmeter.
    @Test func metersShowRMS() {
        let rt = started()
        rt.run(3)
        let am = i("P1", .ammeter)
        var lo = Double.infinity, hi = 0.0
        for _ in 0..<200 { rt.step(); lo = min(lo, rt.state[am].reading); hi = max(hi, rt.state[am].reading) }
        #expect((7...9).contains(rt.state[am].reading), "ammeter \(rt.state[am].reading) A")
        #expect(hi - lo < 0.3, "RMS reading swings \(lo)…\(hi)")
        #expect(abs(rt.state[i("P2", .voltmeter)].reading - 230) < 5)
        #expect(abs(rt.state[i("P4", .voltmeter)].reading - 24) < 0.5, "DC coil voltage shows its average")
        #expect(rt.state[i("M1", .motor3Ph)].speed > 0.9)
        #expect(rt.state[i("H1", .pilotLamp)].lit && !rt.state[i("H2", .pilotLamp)].lit)
        let w = rt.state[i("P3", .wattmeter3Ph)].readings // P1 P2 P3 P S cosφ
        let iRms = rt.state[am].reading
        #expect(abs(w[4] - 3.0.squareRoot() * 400 * iRms) / w[4] < 0.1, "S = √3·V·I")
        #expect(w[3] > 3000 && w[5] > 0.8 && w[5] <= 1.0001, "P \(w[3]) W, cos φ \(w[5])")
    }

    /// Removing L3 stalls the motor and the overload trips within its curve.
    @Test func phaseLossStallsAndTrips() {
        let rt = started()
        rt.run(3)
        let q1 = i("Q1", .mcb3P), f1 = i("F1", .overload), m1 = i("M1", .motor3Ph)
        rt.project.components[q1].openPoles = [2]
        let t0 = rt.time
        var minSpeed = 1.0
        while !rt.state[f1].tripped && rt.time < t0 + 30 {
            rt.step()
            minSpeed = min(minSpeed, rt.state[m1].speed)
        }
        let t = rt.time - t0
        #expect(rt.state[f1].tripped)
        #expect(t > 1 && t < 20, "tripped after \(t) s")
        #expect(minSpeed < 0.3, "motor stalled (lowest speed \(minSpeed))")
        #expect(rt.messages.contains { $0.contains("phase loss") })
        rt.run(0.2)
        #expect(!rt.state[i("K1", .contactorCoil)].energized, "95-96 opened the control circuit")
        let alarm = i("F1", .overloadNC)
        rt.operate(alarm)
        #expect(!rt.state[f1].tripped, "manual reset")
    }

    /// Short circuit L1-N trips the MCB and the simulation keeps running.
    @Test func shortCircuitTripsBreaker() {
        var p = self.p
        p.components += [Component(.resistor, -60, 260, "R9", "1m"), Component(.ground, -60, 300, "PE")]
        p.wires.append(Wire([Pt(40, 220), Pt(-60, 220)]))
        let rt = Runtime(p)
        var ok = true
        for _ in 0..<2000 { ok = ok && rt.step() }
        let q1 = p.index("Q1", .mcb3P)!
        #expect(ok, "simulation kept running")
        #expect(rt.state[q1].tripped)
        #expect(rt.messages.contains { $0.contains("Q1 tripped: magnetic") }, "\(rt.messages)")
        rt.operate(q1)
        #expect(!rt.state[q1].tripped, "click resets it")
    }

    @Test func lampNeedsEightyPercent() {
        func lit(_ volts: String) -> Bool {
            var p = Project(name: "lamp")
            p.components = [Component(.dcVoltage, 0, 0, "G1", volts), Component(.pilotLamp, 0, -80, "H1", "24V"), Component(.ground, 0, 40, "PE")]
            p.wires = [Wire([Pt(0, -120), Pt(60, -120), Pt(60, 40), Pt(0, 40)])]
            let rt = Runtime(p)
            rt.run(0.05)
            return rt.state[1].lit
        }
        #expect(!lit("16.8V"))
        #expect(lit("21V"))
    }
}

@Suite struct StarterTests {
    func peakLineCurrent(_ p: Project, seconds: Double) -> (Runtime, Double) {
        let rt = Runtime(p)
        rt.run(0.05)
        let s2 = p.index("S2", .pushNO)!, f1 = p.index("F1", .overload)!
        rt.press(s2); rt.run(0.1); rt.release(s2)
        var peak = 0.0
        let end = rt.time + seconds
        while rt.time < end { rt.step(); peak = max(peak, rt.state[f1].reading) }
        return (rt, peak)
    }

    /// Star-delta switches after the timer delay; starting current is lower than direct-on-line.
    @Test func starDeltaTransition() {
        let p = Examples.starDelta()
        let k2 = p.index("K2", .contactorCoil)!, k3 = p.index("K3", .contactorCoil)!, m1 = p.index("M1", .motorStarDelta)!
        let rt = Runtime(p)
        rt.run(0.05)
        let s2 = p.index("S2", .pushNO)!
        rt.press(s2); rt.run(0.1); rt.release(s2)
        var starSeen = false, deltaAt: Double?, overlap = false
        let t0 = rt.time
        while rt.time < t0 + 5 {
            rt.step()
            starSeen = starSeen || rt.state[k2].energized
            if deltaAt == nil && rt.state[k3].energized { deltaAt = rt.time - t0 }
            overlap = overlap || (rt.state[k2].energized && rt.state[k3].energized)
        }
        #expect(starSeen)
        #expect(!overlap, "interlocks keep star and delta apart")
        #expect(deltaAt.map { (2.9...3.3).contains($0) } ?? false, "delta at \(String(describing: deltaAt)) s")
        #expect(!rt.state[k2].energized && rt.state[k3].energized)
        #expect(rt.state[m1].speed > 0.9)

        var dolLike = p
        dolLike.components[p.index("K4", .timerCoil)!].value = "24VDC 1ms on-delay"
        let (_, peakStar) = peakLineCurrent(p, seconds: 1)
        let (_, peakDOL) = peakLineCurrent(dolLike, seconds: 1)
        #expect(peakStar < 0.6 * peakDOL, "star \(peakStar) A vs DOL \(peakDOL) A")
    }

    /// Swapping two phases reverses the motor; the interlock blocks the opposite contactor.
    @Test func forwardReverse() {
        let p = Examples.forwardReverse()
        let fwd = p.index("S2", .pushNO)!, rev = p.index("S3", .pushNO)!, stop = p.index("S1", .pushNC)!
        let k1 = p.index("K1", .contactorCoil)!, k2 = p.index("K2", .contactorCoil)!, m1 = p.index("M1", .motor3Ph)!
        let rt = Runtime(p)
        rt.run(0.05)
        rt.press(fwd); rt.run(0.1); rt.release(fwd)
        rt.run(2.5)
        #expect(rt.state[k1].energized && rt.state[m1].speed > 0.9)
        rt.press(rev); rt.run(0.1); rt.release(rev); rt.run(0.1)
        #expect(!rt.state[k2].energized, "K1's NC interlock blocks reverse")
        rt.press(stop); rt.run(0.1); rt.release(stop)
        rt.run(4)
        rt.press(rev); rt.run(0.1); rt.release(rev)
        rt.run(3)
        #expect(rt.state[k2].energized && !rt.state[k1].energized)
        #expect(rt.state[m1].speed < -0.9, "reverse rotation, speed \(rt.state[m1].speed)")
    }

    @Test func singlePhaseSourceAndFrequencyMeter() {
        var p = Project(name: "f")
        p.components = [Component(.source1Ph, 0, 0, "G1", "230V 60Hz"), Component(.freqMeter, 0, 120, "P1"), Component(.ground, 40, 40, "PE")]
        p.wires = [Wire([Pt(0, 40), Pt(0, 80)]), Wire([Pt(0, 160), Pt(20, 160), Pt(20, 40)])]
        let rt = Runtime(p)
        rt.run(0.1)
        #expect(abs(rt.state[1].reading - 60) < 1)
    }
}
