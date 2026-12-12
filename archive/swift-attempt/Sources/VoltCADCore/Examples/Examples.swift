// Built-in example projects. Pins that coincide are connected; wires end on pins or on other wires (T-junction).

private func w(_ pts: [(Double, Double)], _ net: String = "") -> Wire {
    Wire(pts.map { Pt($0.0, $0.1) }, net: net)
}

private func c(_ k: Kind, _ x: Double, _ y: Double, _ d: String, _ v: String? = nil, pins: [String]? = nil) -> Component {
    var comp = Component(k, x, y, d, v)
    if let pins { comp.pins = pins }
    return comp
}

/// Source G1 with L1-L3 to (40|60|80, 80), N bonded to PE at the source.
private func supply(_ x0: Double) -> ([Component], [Wire]) {
    ([c(.source3Ph, x0 + 60, 40, "G1", "400V 50Hz"), c(.ground, x0 + 120, 120, "PE")],
     [w([(x0 + 40, 80), (x0 + 40, 120)], "L1"), w([(x0 + 60, 80), (x0 + 60, 120)], "L2"), w([(x0 + 80, 80), (x0 + 80, 120)], "L3"),
      w([(x0 + 120, 80), (x0 + 120, 120)], "PE"), w([(x0 + 100, 80), (x0 + 100, 100), (x0 + 120, 100)])])
}

private func columns(_ xs: [Double], _ y0: Double, _ y1: Double) -> [Wire] {
    xs.map { w([($0, y0), ($0, y1)]) }
}

public enum Examples {
    public static var all: [Project] { [dol(), starDelta(), forwardReverse()] }

    /// 1. Direct-on-line starter: 400 V power circuit with ammeter on L1, voltmeter L1-N, wattmeter on the motor
    /// feed; 24 V DC control with E-stop, stop, start, seal-in, run and stop lamps, voltmeter on the coil.
    public static func dol() -> Project {
        var (cs, ws) = supply(0)
        cs += [
            c(.voltmeter, -40, 140, "P2", "AC L1-N"), c(.ground, -40, 180, "PE"),
            c(.mcb3P, 60, 160, "Q1", "C16"),
            c(.mainContacts, 60, 280, "K1", "AC-3"),
            c(.overload, 60, 400, "F1", "8A"),
            c(.wattmeter3Ph, 60, 500, "P3", "W"), c(.ground, 100, 500, "PE"),
            c(.ammeter, 40, 580, "P1", "AC"),
            c(.motor3Ph, 60, 680, "M1", "4kW 400V"), c(.ground, 100, 640, "PE"),
            // control
            c(.dcVoltage, 260, 340, "G2", "24V"), c(.ground, 260, 620, "PE"),
            c(.mcb1P, 360, 140, "Q2", "C2"),
            c(.eStop, 360, 220, "S0"),
            c(.overloadNC, 360, 300, "F1"),
            c(.pushNC, 360, 380, "S1", "Stop"),
            c(.pushNO, 360, 460, "S2", "Start"),
            c(.auxNO, 460, 460, "K1", "seal-in"),
            c(.contactorCoil, 360, 540, "K1", "24VDC"),
            c(.voltmeter, 440, 540, "P4", "DC coil"),
            c(.auxNO, 580, 460, "K1", "run", pins: ["43", "44"]),
            c(.pilotLamp, 580, 540, "H1", "24V green"),
            c(.auxNC, 700, 460, "K1", "stopped"),
            c(.pilotLamp, 700, 540, "H2", "24V red"),
        ]
        ws += [w([(-40, 100), (40, 100)])]
        ws += columns([40, 60, 80], 200, 240) + columns([40, 60, 80], 320, 360) + columns([40, 60, 80], 440, 460)
        ws += [w([(60, 540), (60, 640)]), w([(80, 540), (80, 640)]), w([(40, 620), (40, 640)])]
        ws += [
            w([(260, 300), (260, 80), (360, 80), (360, 100)], "+24V"),
            w([(260, 380), (260, 620), (700, 620)], "0V"),
            w([(360, 420), (460, 420)]), w([(360, 500), (460, 500)]),
            w([(360, 580), (360, 620)]), w([(440, 580), (440, 620)]),
            w([(360, 180), (700, 180), (700, 420)]), w([(580, 180), (580, 420)]),
            w([(580, 580), (580, 620)]), w([(700, 580), (700, 620)]),
        ]
        return Project(name: "DOL 3-Phase Motor Starter", components: cs, wires: ws)
    }

    /// 2. Star-delta starter: K1 line, K2 star, K3 delta, K4 on-delay timer switching star → delta, with interlocks.
    public static func starDelta() -> Project {
        var (cs, ws) = supply(-360)
        cs += [
            c(.mcb3P, -300, 160, "Q1", "C32"),
            c(.mainContacts, -300, 280, "K1", "line"),
            c(.overload, -300, 400, "F1", "15A"),
            c(.motorStarDelta, -280, 600, "M1", "7.5kW 400V"), c(.ground, -260, 560, "PE"),
            c(.mainContacts, -300, 720, "K2", "star"),
            c(.mainContacts, -100, 560, "K3", "delta"),
            // control
            c(.dcVoltage, 260, 340, "G2", "24V"), c(.ground, 260, 780, "PE"),
            c(.mcb1P, 360, 140, "Q2", "C2"),
            c(.eStop, 360, 220, "S0"),
            c(.overloadNC, 360, 300, "F1"),
            c(.pushNC, 360, 380, "S1", "Stop"),
            c(.pushNO, 360, 460, "S2", "Start"),
            c(.auxNO, 440, 460, "K1", "seal-in"),
            c(.contactorCoil, 360, 540, "K1", "24VDC"),
            c(.timerCoil, 520, 540, "K4", "24VDC 3s on-delay"),
            c(.timerNC, 600, 540, "K4"),
            c(.auxNC, 600, 620, "K3", "interlock"),
            c(.contactorCoil, 600, 700, "K2", "24VDC"),
            c(.timerNO, 680, 540, "K4"),
            c(.auxNC, 680, 620, "K2", "interlock"),
            c(.contactorCoil, 680, 700, "K3", "24VDC"),
        ]
        let ph: [Double] = [-320, -300, -280]
        ws += columns(ph, 200, 240) + columns(ph, 320, 360) + columns(ph, 440, 560) + columns(ph, 640, 680)
        ws += [
            w([(-320, 760), (-280, 760)]), // star point
            // K3 delta: U1–W2, V1–U2, W1–V2
            w([(-320, 470), (-120, 470), (-120, 520)]), w([(-300, 490), (-100, 490), (-100, 520)]), w([(-280, 510), (-80, 510), (-80, 520)]),
            w([(-120, 600), (-120, 660), (-280, 660)]), w([(-100, 600), (-100, 670), (-320, 670)]), w([(-80, 600), (-80, 650), (-300, 650)]),
            // control
            w([(260, 300), (260, 80), (360, 80), (360, 100)], "+24V"),
            w([(260, 380), (260, 780), (680, 780)], "0V"),
            w([(360, 420), (440, 420)]), w([(360, 500), (680, 500)]),
            w([(360, 580), (360, 780)]), w([(520, 580), (520, 780)]),
            w([(600, 740), (600, 780)]), w([(680, 740), (680, 780)]),
        ]
        return Project(name: "Star-Delta Starter", components: cs, wires: ws)
    }

    /// 3. Forward/reverse starter: K2 swaps L1 and L3; each coil has the other's NC contact as interlock.
    public static func forwardReverse() -> Project {
        var (cs, ws) = supply(0)
        cs += [
            c(.mcb3P, 60, 160, "Q1", "C16"),
            c(.mainContacts, 60, 300, "K1", "forward"),
            c(.mainContacts, 200, 300, "K2", "reverse"),
            c(.overload, 60, 440, "F1", "8A"),
            c(.motor3Ph, 60, 560, "M1", "4kW 400V"), c(.ground, 100, 520, "PE"),
            // control
            c(.dcVoltage, 300, 340, "G2", "24V"), c(.ground, 300, 700, "PE"),
            c(.mcb1P, 400, 140, "Q2", "C2"),
            c(.eStop, 400, 220, "S0"),
            c(.overloadNC, 400, 300, "F1"),
            c(.pushNC, 400, 380, "S1", "Stop"),
            c(.pushNO, 400, 460, "S2", "Forward"),
            c(.auxNC, 400, 540, "K2", "interlock"),
            c(.contactorCoil, 400, 620, "K1", "24VDC"),
            c(.auxNO, 480, 460, "K1", "seal-in"),
            c(.pushNO, 560, 460, "S3", "Reverse"),
            c(.auxNC, 560, 540, "K1", "interlock"),
            c(.contactorCoil, 560, 620, "K2", "24VDC"),
            c(.auxNO, 640, 460, "K2", "seal-in"),
        ]
        ws += columns([40, 60, 80], 200, 260) + columns([40, 60, 80], 340, 400) + columns([40, 60, 80], 480, 520)
        ws += [
            w([(40, 220), (180, 220), (180, 260)]), w([(60, 230), (200, 230), (200, 260)]), w([(80, 240), (220, 240), (220, 260)]),
            // K2 outputs swapped: L1 → W, L3 → U
            w([(180, 340), (180, 390), (80, 390)]), w([(200, 340), (200, 380), (60, 380)]), w([(220, 340), (220, 370), (40, 370)]),
            // control
            w([(300, 300), (300, 80), (400, 80), (400, 100)], "+24V"),
            w([(300, 380), (300, 700), (560, 700)], "0V"),
            w([(400, 420), (640, 420)]), w([(400, 500), (480, 500)]), w([(560, 500), (640, 500)]),
            w([(400, 660), (400, 700)]), w([(560, 660), (560, 700)]),
        ]
        return Project(name: "Forward/Reverse Starter", components: cs, wires: ws)
    }
}
