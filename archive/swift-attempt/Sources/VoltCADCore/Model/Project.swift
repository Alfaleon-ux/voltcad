import Foundation

public struct Pt: Codable, Hashable, Sendable {
    public var x: Double
    public var y: Double
    public init(_ x: Double, _ y: Double) { self.x = x; self.y = y }
}

public struct Component: Codable, Equatable, Sendable {
    public var kind: Kind
    public var x: Double
    public var y: Double
    public var rot: Int = 0
    public var mirrorX = false
    public var mirrorY = false
    public var designator: String
    public var value: String
    /// Terminal markings, editable (e.g. 43-44 for a second NO auxiliary).
    public var pins: [String]
    /// Initial position of a selector switch.
    public var position = 0
    /// Fault injection: poles that are physically open (a missing phase, a pulled fuse).
    public var openPoles: [Int] = []

    public init(_ kind: Kind, _ x: Double, _ y: Double, _ designator: String, _ value: String? = nil) {
        self.kind = kind
        self.x = x
        self.y = y
        self.designator = designator
        self.value = value ?? kind.info.value
        self.pins = kind.info.pins.map(\.name)
    }

    enum CodingKeys: String, CodingKey { case kind, x, y, rot, mirrorX, mirrorY, designator, value, pins, position, openPoles }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        kind = try c.decode(Kind.self, forKey: .kind)
        x = try c.decode(Double.self, forKey: .x)
        y = try c.decode(Double.self, forKey: .y)
        rot = try c.decodeIfPresent(Int.self, forKey: .rot) ?? 0
        mirrorX = try c.decodeIfPresent(Bool.self, forKey: .mirrorX) ?? false
        mirrorY = try c.decodeIfPresent(Bool.self, forKey: .mirrorY) ?? false
        designator = try c.decode(String.self, forKey: .designator)
        value = try c.decodeIfPresent(String.self, forKey: .value) ?? kind.info.value
        pins = try c.decodeIfPresent([String].self, forKey: .pins) ?? kind.info.pins.map(\.name)
        position = try c.decodeIfPresent(Int.self, forKey: .position) ?? 0
        openPoles = try c.decodeIfPresent([Int].self, forKey: .openPoles) ?? []
    }

    /// Local symbol coordinates → sheet coordinates (mirror, then rotate clockwise in 90° steps; y points down).
    public func transform(_ lx: Double, _ ly: Double) -> Pt {
        var (px, py) = (mirrorX ? -lx : lx, mirrorY ? -ly : ly)
        switch ((rot % 4) + 4) % 4 {
        case 1: (px, py) = (-py, px)
        case 2: (px, py) = (-px, -py)
        case 3: (px, py) = (py, -px)
        default: break
        }
        return Pt(x + px, y + py)
    }

    public var pinCount: Int { kind.info.pins.count }

    public func pinPos(_ i: Int) -> Pt {
        let p = kind.info.pins[i]
        return transform(p.x, p.y)
    }

    public func pinLabel(_ i: Int) -> String { i < pins.count ? pins[i] : kind.info.pins[i].name }
}

public struct Wire: Codable, Equatable, Sendable {
    public var points: [Pt]
    /// Net label / wire number carried by this wire ("" = automatic).
    public var net: String = ""

    public init(_ points: [Pt], net: String = "") {
        self.points = points
        self.net = net
    }

    enum CodingKeys: String, CodingKey { case points, net }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        points = try c.decode([Pt].self, forKey: .points)
        net = try c.decodeIfPresent(String.self, forKey: .net) ?? ""
    }
}

public enum Method: String, Codable, Sendable {
    case backwardEuler, trapezoidal
}

public struct SimSettings: Codable, Equatable, Sendable {
    public var dt = 1e-4
    public var method = Method.backwardEuler
    /// Mains frequency: sets the RMS / power averaging window (one cycle).
    public var mainsHz = 50.0
    public init() {}
}

public struct Project: Codable, Equatable, Sendable {
    public var name: String
    public var components: [Component] = []
    public var wires: [Wire] = []
    public var sim = SimSettings()

    public init(name: String, components: [Component] = [], wires: [Wire] = []) {
        self.name = name
        self.components = components
        self.wires = wires
    }

    enum CodingKeys: String, CodingKey { case name, components, wires, sim }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        name = try c.decodeIfPresent(String.self, forKey: .name) ?? "Untitled"
        components = try c.decodeIfPresent([Component].self, forKey: .components) ?? []
        wires = try c.decodeIfPresent([Wire].self, forKey: .wires) ?? []
        sim = try c.decodeIfPresent(SimSettings.self, forKey: .sim) ?? SimSettings()
    }

    /// Next free designator for an IEC prefix: K1, K2, ...
    public func nextDesignator(_ prefix: String) -> String {
        var n = 1
        while components.contains(where: { $0.designator == "\(prefix)\(n)" }) { n += 1 }
        return "\(prefix)\(n)"
    }

    public func index(_ designator: String, _ kind: Kind) -> Int? {
        components.firstIndex { $0.designator == designator && $0.kind == kind }
    }

    /// `.voltcad` document contents.
    public func jsonData() throws -> Data {
        let e = JSONEncoder()
        e.outputFormatting = [.prettyPrinted, .sortedKeys]
        return try e.encode(self)
    }

    public static func load(_ data: Data) throws -> Project {
        try JSONDecoder().decode(Project.self, from: data)
    }
}
