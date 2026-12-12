//! Phase identification for 3-phase diagnosis: every net gets L1/L2/L3/N/PE or a control-circuit class.
//! Phases start at the supply terminals and carry through switching and protective devices (breakers,
//! fuses, contacts, overloads, terminals, meters), whatever their state, so a wire keeps its colour after
//! a breaker. Control nets (transformer secondaries, DC supplies) get their own class.

use crate::components::{Component, Kind};
use crate::library::Model;
use crate::netlist::Netlist;
use crate::project::Project;
use crate::geom::Color32;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    L1,
    L2,
    L3,
    N,
    PE,
    CtrlAc,
    CtrlDc,
    None,
}

impl Phase {
    pub fn name(self) -> &'static str {
        match self {
            Phase::L1 => "L1",
            Phase::L2 => "L2",
            Phase::L3 => "L3",
            Phase::N => "N",
            Phase::PE => "PE",
            Phase::CtrlAc => "CTRL AC",
            Phase::CtrlDc => "CTRL DC",
            Phase::None => "",
        }
    }
    pub const LEGEND: [Phase; 7] = [Phase::L1, Phase::L2, Phase::L3, Phase::N, Phase::PE, Phase::CtrlAc, Phase::CtrlDc];
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scheme {
    /// IEC 60446 / IEC 60204-1: brown, black, grey; N blue; PE green-yellow.
    Iec,
    /// Older US / Indonesian: red, yellow, blue.
    UsId,
    /// Okabe–Ito colour-blind-safe palette.
    ColorBlind,
}

impl Scheme {
    pub fn label(self) -> &'static str {
        match self {
            Scheme::Iec => "IEC 60446 (brown / black / grey)",
            Scheme::UsId => "Older US / Indonesian (red / yellow / blue)",
            Scheme::ColorBlind => "Colour-blind safe (Okabe-Ito)",
        }
    }
}

/// Phase colour; `None` means "draw in the normal monochrome ink". PE's stripe colour comes from `pe_stripe`.
pub fn color(p: Phase, s: Scheme) -> Option<Color32> {
    let c = |r, g, b| Some(Color32::from_rgb(r, g, b));
    match (s, p) {
        (_, Phase::None) => None,
        (Scheme::Iec, Phase::L1) => c(168, 104, 50),
        (Scheme::Iec, Phase::L2) => c(26, 26, 26),
        (Scheme::Iec, Phase::L3) => c(150, 150, 150),
        (Scheme::Iec | Scheme::UsId, Phase::PE) => c(40, 165, 70),
        (Scheme::Iec, Phase::N) => c(45, 120, 235),
        (Scheme::UsId, Phase::L1) => c(225, 55, 45),
        (Scheme::UsId, Phase::L2) => c(236, 200, 40),
        (Scheme::UsId, Phase::L3) => c(50, 110, 235),
        (Scheme::UsId, Phase::N) => c(225, 225, 225),
        (Scheme::ColorBlind, Phase::L1) => c(230, 159, 0),
        (Scheme::ColorBlind, Phase::L2) => c(86, 180, 233),
        (Scheme::ColorBlind, Phase::L3) => c(0, 158, 115),
        (Scheme::ColorBlind, Phase::N) => c(0, 114, 178),
        (Scheme::ColorBlind, Phase::PE) => c(240, 228, 66),
        (Scheme::ColorBlind, Phase::CtrlAc) => c(204, 121, 167),
        (Scheme::ColorBlind, Phase::CtrlDc) => c(213, 94, 0),
        (_, Phase::CtrlAc) => c(240, 140, 40),
        (_, Phase::CtrlDc) => c(130, 195, 255),
    }
}

/// Second colour drawn as stripes on PE (green-yellow).
pub fn pe_stripe(s: Scheme) -> Color32 {
    if s == Scheme::ColorBlind { Color32::from_rgb(30, 30, 30) } else { Color32::from_rgb(235, 205, 40) }
}

/// Pin pairs a phase passes through regardless of the device state.
pub fn pass_pairs(c: &Component) -> Vec<(usize, usize)> {
    use Kind::*;
    match c.kind {
        Mccb | MainContacts | Overload => vec![(0, 1), (2, 3), (4, 5)],
        Mcb | Fuse | Terminal | Ammeter | AuxNO | AuxNC | PushNO | PushNC | EStop | OverloadNC | OverloadNO | ToggleSwitch | Selector | LimitSwitch | TimerNO | TimerNC => vec![(0, 1)],
        Lib(_) => match &c.kind.lib().unwrap().model {
            Model::Switch { poles, .. } => poles.iter().map(|p| (p.0, p.1)).collect(),
            Model::Breaker { poles, .. } => poles.clone(),
            Model::Meter { ipath: Some(p), .. } => vec![*p],
            Model::Short => (1..c.pin_count()).map(|k| (0, k)).collect(),
            _ => vec![],
        },
        _ => vec![],
    }
}

/// Components that couple different classes and must not merge them while spreading control classes.
fn couples(c: &Component) -> bool {
    matches!(c.kind, Kind::AcSource3Ph | Kind::AcSource1Ph | Kind::DcVoltage | Kind::Transformer | Kind::Motor3Ph)
        || matches!(c.kind.lib().map(|d| &d.model), Some(Model::Xfmr3 | Model::DcSupply | Model::Bridge | Model::Motor { .. } | Model::Switch { coil: Some(_), .. }))
}

/// Phase of every net.
pub fn analyze(p: &Project, nl: &Netlist) -> Vec<Phase> {
    let n = nl.nets.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for (ci, c) in p.components.iter().enumerate() {
        for (a, b) in pass_pairs(c) {
            if let (Some(x), Some(y)) = (nl.pin_net(ci, a), nl.pin_net(ci, b)) {
                let (rx, ry) = (find(&mut parent, x), find(&mut parent, y));
                parent[rx] = ry;
            }
        }
    }
    let mut class = vec![Phase::None; n];
    let seed = |parent: &mut Vec<usize>, class: &mut Vec<Phase>, ci: usize, pin: usize, ph: Phase| {
        if let Some(net) = nl.pin_net(ci, pin) {
            let r = find(parent, net);
            if class[r] == Phase::None {
                class[r] = ph;
            }
        }
    };
    // Supplies first (three-phase wins over control classes).
    for (ci, c) in p.components.iter().enumerate() {
        match (c.kind, c.kind.lib().map(|d| &d.model)) {
            (Kind::AcSource3Ph, _) => {
                for (pin, ph) in [(0, Phase::L1), (1, Phase::L2), (2, Phase::L3), (3, Phase::N)] {
                    seed(&mut parent, &mut class, ci, pin, ph);
                }
            }
            (_, Some(Model::Xfmr3)) => {
                for (pin, ph) in [(3, Phase::L1), (4, Phase::L2), (5, Phase::L3), (6, Phase::N)] {
                    seed(&mut parent, &mut class, ci, pin, ph);
                }
            }
            _ => {}
        }
    }
    for (ci, c) in p.components.iter().enumerate() {
        match (c.kind, c.kind.lib().map(|d| &d.model)) {
            (Kind::Transformer, _) => {
                seed(&mut parent, &mut class, ci, 2, Phase::CtrlAc);
                seed(&mut parent, &mut class, ci, 3, Phase::CtrlAc);
            }
            (Kind::AcSource1Ph, _) => {
                seed(&mut parent, &mut class, ci, 0, Phase::CtrlAc);
                seed(&mut parent, &mut class, ci, 1, Phase::N);
            }
            (Kind::DcVoltage, _) => {
                seed(&mut parent, &mut class, ci, 0, Phase::CtrlDc);
                seed(&mut parent, &mut class, ci, 1, Phase::CtrlDc);
            }
            (_, Some(Model::DcSupply)) => {
                seed(&mut parent, &mut class, ci, 2, Phase::CtrlDc);
                seed(&mut parent, &mut class, ci, 3, Phase::CtrlDc);
            }
            _ => {}
        }
    }
    let mut out: Vec<Phase> = (0..n).map(|i| class[find(&mut parent, i)]).collect();
    // Control classes spread through loads (coils, lamps) within the control circuit.
    for _ in 0..32 {
        let mut changed = false;
        for (ci, c) in p.components.iter().enumerate().filter(|(_, c)| !couples(c)) {
            let nets: Vec<usize> = (0..c.pin_count()).filter_map(|i| nl.pin_net(ci, i)).collect();
            if let Some(ctrl) = nets.iter().map(|&k| out[k]).find(|ph| matches!(ph, Phase::CtrlAc | Phase::CtrlDc)) {
                for &k in &nets {
                    if out[k] == Phase::None {
                        out[k] = ctrl;
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
    for (i, net) in nl.nets.iter().enumerate() {
        if net.ground {
            out[i] = Phase::PE;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dol_phases_follow_through_breaker_contactor_and_overload() {
        let p = crate::examples::dol_starter();
        let nl = crate::netlist::build(&p);
        let ph = analyze(&p, &nl);
        let motor = p.components.iter().position(|c| c.kind == Kind::Motor3Ph).unwrap();
        assert_eq!(ph[nl.pin_net(motor, 0).unwrap()], Phase::L1, "M1.U is on L1 after Q1, KM1, F4 and X1");
        assert_eq!(ph[nl.pin_net(motor, 1).unwrap()], Phase::L2);
        assert_eq!(ph[nl.pin_net(motor, 2).unwrap()], Phase::L3);
        let coil = p.components.iter().position(|c| c.kind == Kind::ContactorCoil).unwrap();
        assert_eq!(ph[nl.pin_net(coil, 0).unwrap()], Phase::CtrlAc, "control circuit from the 24 V transformer");
    }
}
