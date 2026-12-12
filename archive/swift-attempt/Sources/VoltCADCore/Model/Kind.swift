// Part catalogue: every symbol kind with its IEC / EN 50005 terminal markings and pin geometry.

public struct PinDef: Sendable {
    public let name: String
    public let x: Double
    public let y: Double
}

public enum Category: String, Sendable, CaseIterable {
    case supply, protection, control, load, meter, electronics
}

public struct KindInfo: Sendable {
    public let name: String
    public let category: Category
    /// IEC 81346 letter code used for auto-numbering (Q, K, F, S, H, M, X, P...).
    public let prefix: String
    public let value: String
    public let pins: [PinDef]
}

public enum Kind: String, Codable, CaseIterable, Sendable {
    // Supplies
    case source3Ph, source1Ph, dcVoltage, dcCurrent, ground
    // Protection
    case mcb1P, mcb2P, mcb3P, mccb3P, fuse, rcd
    // Contactor
    case contactorCoil, mainContacts, auxNO, auxNC
    // Thermal overload
    case overload, overloadNC, overloadNO
    // Operators
    case pushNO, pushNC, eStop, selector2, selector3, limitSwitch
    // Timer relay
    case timerCoil, timerNO, timerNC
    // Loads
    case pilotLamp, motor3Ph, motorStarDelta, terminal
    // Meters
    case voltmeter, ammeter, clampAmmeter, wattmeter1Ph, wattmeter3Ph, pfMeter, kWhMeter, freqMeter
    // Electronics
    case resistor, capacitor, inductor, diode, led, npn, nmos, opAmp

    private static func p(_ list: [(String, Double, Double)]) -> [PinDef] {
        list.map { PinDef(name: $0.0, x: $0.1, y: $0.2) }
    }
    private static let two = p([("1", 0, -40), ("2", 0, 40)])
    private static let fourPair = p([("1", 0, -40), ("2", 0, 40), ("3", 20, -40), ("4", 20, 40)])
    private static let six = p([("1", -20, -40), ("2", -20, 40), ("3", 0, -40), ("4", 0, 40), ("5", 20, -40), ("6", 20, 40)])
    private static let meter = p([("+", 0, -40), ("-", 0, 40)])
    private static let wattPins = p([("I1", 0, -40), ("I2", 0, 40), ("N", 40, 0)])

    public var info: KindInfo {
        let i = { (name: String, c: Category, prefix: String, value: String, pins: [PinDef]) in
            KindInfo(name: name, category: c, prefix: prefix, value: value, pins: pins)
        }
        switch self {
        case .source3Ph: return i("3-Phase AC Source", .supply, "G", "400V 50Hz", Kind.p([("L1", -20, 40), ("L2", 0, 40), ("L3", 20, 40), ("N", 40, 40), ("PE", 60, 40)]))
        case .source1Ph: return i("1-Phase AC Source", .supply, "G", "230V 50Hz", Kind.p([("L", 0, 40), ("N", 20, 40), ("PE", 40, 40)]))
        case .dcVoltage: return i("DC Voltage Source", .supply, "G", "24V", Kind.p([("+", 0, -40), ("-", 0, 40)]))
        case .dcCurrent: return i("DC Current Source", .supply, "G", "10mA", Kind.two)
        case .ground: return i("Protective Earth / Ground", .supply, "PE", "PE", Kind.p([("PE", 0, 0)]))
        case .mcb1P: return i("MCB 1-pole", .protection, "Q", "C6", Kind.two)
        case .mcb2P: return i("MCB 2-pole", .protection, "Q", "C10", Kind.fourPair)
        case .mcb3P: return i("MCB 3-pole", .protection, "Q", "C16", Kind.six)
        case .mccb3P: return i("MCCB 3-pole", .protection, "Q", "63A", Kind.six)
        case .fuse: return i("Fuse", .protection, "F", "10A gG", Kind.two)
        case .rcd: return i("RCD 2-pole", .protection, "Q", "40A 30mA", Kind.fourPair)
        case .contactorCoil: return i("Contactor Coil", .control, "K", "24VDC", Kind.p([("A1", 0, -40), ("A2", 0, 40)]))
        case .mainContacts: return i("Contactor Main Contacts 3P", .control, "K", "AC-3", Kind.six)
        case .auxNO: return i("Auxiliary Contact NO", .control, "K", "NO", Kind.p([("13", 0, -40), ("14", 0, 40)]))
        case .auxNC: return i("Auxiliary Contact NC", .control, "K", "NC", Kind.p([("21", 0, -40), ("22", 0, 40)]))
        case .overload: return i("Thermal Overload Relay", .protection, "F", "8A", Kind.six)
        case .overloadNC: return i("Overload Trip Contact NC", .protection, "F", "95-96", Kind.p([("95", 0, -40), ("96", 0, 40)]))
        case .overloadNO: return i("Overload Alarm Contact NO", .protection, "F", "97-98", Kind.p([("97", 0, -40), ("98", 0, 40)]))
        case .pushNO: return i("Push Button NO", .control, "S", "Start", Kind.p([("13", 0, -40), ("14", 0, 40)]))
        case .pushNC: return i("Push Button NC", .control, "S", "Stop", Kind.p([("11", 0, -40), ("12", 0, 40)]))
        case .eStop: return i("Emergency Stop (latching)", .control, "S", "E-Stop", Kind.p([("11", 0, -40), ("12", 0, 40)]))
        case .selector2: return i("Selector Switch 2-position", .control, "S", "0-1", Kind.p([("13", 0, -40), ("14", 0, 40)]))
        case .selector3: return i("Selector Switch 3-position", .control, "S", "1-0-2", Kind.p([("13", 0, -40), ("14", 0, 40), ("23", 20, -40), ("24", 20, 40)]))
        case .limitSwitch: return i("Limit Switch", .control, "S", "LS", Kind.p([("13", 0, -40), ("14", 0, 40), ("21", 20, -40), ("22", 20, 40)]))
        case .timerCoil: return i("Timer Relay Coil", .control, "K", "24VDC 3s on-delay", Kind.p([("A1", 0, -40), ("A2", 0, 40)]))
        case .timerNO: return i("Timer Contact NO", .control, "K", "15-18", Kind.p([("15", 0, -40), ("18", 0, 40)]))
        case .timerNC: return i("Timer Contact NC", .control, "K", "15-16", Kind.p([("15", 0, -40), ("16", 0, 40)]))
        case .pilotLamp: return i("Pilot Lamp", .load, "H", "24V green", Kind.p([("X1", 0, -40), ("X2", 0, 40)]))
        case .motor3Ph: return i("3-Phase Motor", .load, "M", "4kW 400V", Kind.p([("U", -20, -40), ("V", 0, -40), ("W", 20, -40), ("PE", 40, -40)]))
        case .motorStarDelta: return i("Star-Delta Motor", .load, "M", "7.5kW 400V", Kind.p([("U1", -40, -40), ("V1", -20, -40), ("W1", 0, -40), ("PE", 20, -40), ("U2", -40, 40), ("V2", -20, 40), ("W2", 0, 40)]))
        case .terminal: return i("Terminal Block", .load, "X", "1", Kind.p([("1", 0, -20), ("2", 0, 20)]))
        case .voltmeter: return i("Voltmeter", .meter, "P", "AC", Kind.meter)
        case .ammeter: return i("Ammeter", .meter, "P", "AC", Kind.meter)
        case .clampAmmeter: return i("Clamp Ammeter", .meter, "P", "AC", Kind.meter)
        case .wattmeter1Ph: return i("Wattmeter 1-phase", .meter, "P", "W", Kind.wattPins)
        case .wattmeter3Ph: return i("Wattmeter 3-phase", .meter, "P", "W", Kind.p([("L1", -20, -40), ("L1'", -20, 40), ("L2", 0, -40), ("L2'", 0, 40), ("L3", 20, -40), ("L3'", 20, 40), ("N", 40, 0)]))
        case .pfMeter: return i("Power Factor Meter", .meter, "P", "cos φ", Kind.wattPins)
        case .kWhMeter: return i("kWh Meter", .meter, "P", "kWh", Kind.wattPins)
        case .freqMeter: return i("Frequency Meter", .meter, "P", "Hz", Kind.meter)
        case .resistor: return i("Resistor", .electronics, "R", "10k", Kind.two)
        case .capacitor: return i("Capacitor", .electronics, "C", "1u", Kind.two)
        case .inductor: return i("Inductor", .electronics, "L", "10m", Kind.two)
        case .diode: return i("Diode", .electronics, "D", "1N4148", Kind.p([("A", 0, -40), ("K", 0, 40)]))
        case .led: return i("LED", .electronics, "D", "red", Kind.p([("A", 0, -40), ("K", 0, 40)]))
        case .npn: return i("BJT NPN", .electronics, "Q", "beta=100", Kind.p([("C", 20, -40), ("B", -40, 0), ("E", 20, 40)]))
        case .nmos: return i("MOSFET N-channel", .electronics, "Q", "Vth=2V K=0.5", Kind.p([("D", 20, -40), ("G", -40, 0), ("S", 20, 40)]))
        case .opAmp: return i("Op-Amp", .electronics, "U", "±15V", Kind.p([("-", -60, -20), ("+", -60, 20), ("OUT", 60, 0)]))
        }
    }

    /// The part that owns a device designator (coil, timer, overload relay).
    public var isDeviceHead: Bool { [.contactorCoil, .timerCoil, .overload].contains(self) }

    /// Symbols that belong to a device and share its designator.
    public var isDeviceSymbol: Bool {
        isDeviceHead || [.mainContacts, .auxNO, .auxNC, .timerNO, .timerNC, .overloadNC, .overloadNO].contains(self)
    }

    /// Kinds of head a linked contact may follow.
    public var heads: [Kind] {
        switch self {
        case .mainContacts, .auxNO, .auxNC: return [.contactorCoil, .timerCoil]
        case .timerNO, .timerNC: return [.timerCoil]
        case .overloadNC, .overloadNO: return [.overload]
        default: return []
        }
    }

    /// Operated by the user during simulation.
    public var isOperable: Bool {
        [.mcb1P, .mcb2P, .mcb3P, .mccb3P, .fuse, .rcd, .pushNO, .pushNC, .eStop, .selector2, .selector3, .limitSwitch, .overloadNC, .overloadNO, .overload].contains(self)
    }

    /// Pin pairs that switch (pole index = position in the list).
    public var poles: [(Int, Int)] {
        switch self {
        case .mcb1P, .fuse, .auxNO, .auxNC, .overloadNC, .overloadNO, .pushNO, .pushNC, .eStop, .selector2, .timerNO, .timerNC: return [(0, 1)]
        case .mcb2P, .rcd, .selector3, .limitSwitch: return [(0, 1), (2, 3)]
        case .mcb3P, .mccb3P, .mainContacts: return [(0, 1), (2, 3), (4, 5)]
        default: return []
        }
    }

    /// Supply and motor terminals that must be bonded to protective earth.
    public var pePin: Int? {
        switch self {
        case .source3Ph: return 4
        case .source1Ph: return 2
        case .motor3Ph: return 3
        case .motorStarDelta: return 3
        default: return nil
        }
    }
}
