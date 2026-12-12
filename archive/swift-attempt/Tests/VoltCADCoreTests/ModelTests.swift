import Foundation
import Testing
@testable import VoltCADCore

@Suite struct ParsingTests {
    @Test func siValues() {
        #expect(parseSI("10k") == 10_000)
        #expect(parseSI("24VDC") == 24)
        #expect(parseSI("C16") == 16)
        #expect(abs(parseSI("1u")! - 1e-6) < 1e-15)
        #expect(parseHz("400V 50Hz") == 50)
        #expect(parseSeconds("24VDC 3s on-delay") == 3)
        #expect(parseSeconds("24VDC 500ms off-delay") == 0.5)
        #expect(parseAll("40A 30mA") == [40, 0.03])
        #expect(isAC("230VAC") && !isAC("24VDC"))
    }

    @Test func breakerCurves() {
        #expect(BreakerSpec("C16", kind: .mcb3P) == BreakerSpec("16A C", kind: .mcb3P))
        let b = BreakerSpec("B10", kind: .mcb1P), c = BreakerSpec("C10", kind: .mcb1P), d = BreakerSpec("D10", kind: .mcb1P)
        #expect(b.rated == 10 && (3...5).contains(b.magnetic))
        #expect((5...10).contains(c.magnetic))
        #expect((10...20).contains(d.magnetic))
    }

    @Test func pinsFollowRotationAndMirror() {
        var r = Component(.resistor, 100, 100, "R1")
        r.rot = 1
        #expect(r.pinPos(0) == Pt(140, 100))
        #expect(r.pinPos(1) == Pt(60, 100))
        var m = Component(.motor3Ph, 0, 0, "M1")
        m.mirrorX = true
        #expect(m.pinPos(0) == Pt(20, -40))
    }

    @Test func everyKindHasPinsAndPrefix() {
        for k in Kind.allCases {
            #expect(!k.info.pins.isEmpty)
            #expect(!k.info.prefix.isEmpty)
            for pole in k.poles { #expect(pole.1 < k.info.pins.count) }
        }
    }

    @Test func autoNumbering() {
        let p = Examples.dol()
        #expect(p.nextDesignator("K") == "K2")
        #expect(p.nextDesignator("M") == "M2")
    }
}

@Suite struct DocumentTests {
    /// Section 7: save, close, reopen gives the same drawing.
    @Test func saveCloseReopen() throws {
        for p in Examples.all {
            let url = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString + ".voltcad")
            try p.jsonData().write(to: url)
            let back = try Project.load(Data(contentsOf: url))
            try? FileManager.default.removeItem(at: url)
            #expect(back == p)
        }
    }

    @Test func oldFilesWithMissingFieldsStillOpen() throws {
        let json = #"{"name":"x","components":[{"kind":"resistor","x":0,"y":0,"designator":"R1"}],"wires":[{"points":[{"x":0,"y":40},{"x":0,"y":80}]}]}"#
        let p = try Project.load(Data(json.utf8))
        #expect(p.components[0].value == "10k")
        #expect(p.components[0].pins == ["1", "2"])
        #expect(p.sim.dt == 1e-4)
    }
}

@Suite struct NetlistTests {
    @Test func examplesPassRulesCheck() {
        for p in Examples.all {
            let issues = Netlist(p).erc(p)
            #expect(issues.isEmpty, "\(p.name): \(issues)")
        }
    }

    @Test func tJunctionJoinsAndCrossingsDoNot() {
        // Horizontal wire with a vertical one ending on it (T) and another crossing it.
        var p = Project(name: "t")
        p.components = [Component(.resistor, 0, 0, "R1"), Component(.resistor, 100, 0, "R2"), Component(.resistor, 200, 0, "R3")]
        p.wires = [
            Wire([Pt(0, 40), Pt(200, 40)]),
            Wire([Pt(100, 60), Pt(100, 40)]), // T onto the horizontal wire
            Wire([Pt(150, 20), Pt(150, 60)]), // crosses without a dot
        ]
        let nl = Netlist(p)
        #expect(nl.pinNet(0, 1) == nl.pinNet(2, 1))
        #expect(nl.junctions.contains(Pt(100, 40)))
        #expect(!nl.junctions.contains(Pt(150, 40)))
        #expect(nl.pinNet(1, 1) == nl.pinNet(0, 1)) // R2.2 sits on the wire
    }

    @Test func rulesCheckFindsProblems() {
        var p = Examples.dol()
        p.components.append(Component(.auxNO, 900, 0, "K9"))                 // contact without coil
        p.components.append(Component(.contactorCoil, 1000, 0, "K8"))         // coil without contacts
        p.components.append(Component(.pushNO, 1100, 0, "S1"))                // duplicate S1 + unconnected
        p.components.append(Component(.motor3Ph, 1300, 0, "M2"))              // missing PE
        p.wires.append(Wire([Pt(40, 100), Pt(40, 110), Pt(60, 110)]))       // L1–L2 short
        let msgs = Netlist(p).erc(p).map(\.message).joined(separator: "\n")
        for needle in ["has no coil", "K8 has no contacts", "Duplicate designator S1", "Unconnected pin S1.13", "Missing PE: M2", "Short circuit: G1 L1–L2"] {
            #expect(msgs.contains(needle), "missing: \(needle)\n\(msgs)")
        }
    }

    @Test func netNamesAndWireNumbers() {
        let p = Examples.dol()
        let nl = Netlist(p)
        let names = Set(nl.nets.map(\.name))
        #expect(names.isSuperset(of: ["L1", "L2", "L3", "PE", "+24V", "0V"]))
        #expect(names.contains("1")) // automatic wire numbers
        #expect(nl.report(p).contains("K1 Contactor Coil [24VDC] A1="))
        #expect(nl.report(p).contains("K1.A1"))
    }
}
