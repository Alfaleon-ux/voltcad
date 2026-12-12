//! Headless simulation API. The UI (or a test, or a script) owns a `Sim`, presses buttons by designator,
//! steps simulated time and reads meters and events; it never touches the solver directly.

use crate::components::Kind;
use crate::netlist::{self, Netlist};
use crate::project::Project;
use crate::solver::Runtime;

#[derive(Debug)]
pub enum SimError {
    /// The circuit can't be solved (e.g. a short between ideal sources). The text says why.
    Unsolvable(String),
    /// No part has that designator (or it can't be operated).
    NoSuchPart(String),
}

impl std::fmt::Display for SimError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SimError::Unsolvable(e) => write!(f, "the circuit can't be simulated: {e}"),
            SimError::NoSuchPart(d) => write!(f, "no operable part {d}"),
        }
    }
}

impl std::error::Error for SimError {}

pub type Result<T> = std::result::Result<T, SimError>;

/// One part's live values.
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    pub designator: String,
    pub kind: Kind,
    /// Instantaneous meter value (V, A, W …) or the part's main reading.
    pub value: f64,
    /// RMS over the last mains cycle (AC meters), else equal to `value`.
    pub rms: f64,
    pub energized: bool,
    pub closed: bool,
    pub tripped: bool,
    /// Motor speed as a fraction of synchronous speed (signed: negative = reverse).
    pub speed: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Power {
    pub p: f64,
    pub s: f64,
    pub cos_phi: f64,
}

pub struct Sim {
    project: Project,
    netlist: Netlist,
    rt: Runtime,
}

impl Sim {
    pub fn new(project: &Project) -> Result<Sim> {
        let project = project.clone();
        let netlist = netlist::build(&project);
        let mut rt = Runtime::new(&project, &netlist, &[]);
        if let Some(e) = rt.error.take() {
            return Err(SimError::Unsolvable(e));
        }
        Ok(Sim { project, netlist, rt })
    }

    pub fn project(&self) -> &Project {
        &self.project
    }

    pub fn netlist(&self) -> &Netlist {
        &self.netlist
    }

    /// The underlying runtime, for drawing live state.
    pub fn runtime(&self) -> &Runtime {
        &self.rt
    }

    /// Simulated time in seconds.
    pub fn time(&self) -> f64 {
        self.rt.sim.t
    }

    /// Advance simulated time by `dt` seconds (whole solver steps). Stops early and returns the error
    /// if the circuit becomes unsolvable.
    pub fn step(&mut self, dt: f64) -> Result<()> {
        let h = self.project.sim.dt.max(1e-7);
        let n = (dt / h).round().max(1.0) as usize;
        for _ in 0..n {
            if !self.rt.step(&self.project) {
                return Err(SimError::Unsolvable(self.rt.error.clone().unwrap_or_else(|| "solver failed".into())));
            }
        }
        Ok(())
    }

    fn operable(&self, designator: &str) -> Result<Vec<usize>> {
        let v: Vec<usize> = self.project.components.iter().enumerate().filter(|(_, c)| c.designator == designator && c.kind.clickable()).map(|(i, _)| i).collect();
        if v.is_empty() { Err(SimError::NoSuchPart(designator.into())) } else { Ok(v) }
    }

    /// Operate a part: push buttons are held until `release`; an E-stop latches until `reset`; a breaker
    /// or switch is switched off (actuated).
    pub fn press(&mut self, designator: &str) -> Result<()> {
        for i in self.operable(designator)? {
            self.project.components[i].actuated = true;
        }
        Ok(())
    }

    /// Let go of a push button. Latching devices (E-stop, breakers, switches) stay where they are.
    pub fn release(&mut self, designator: &str) -> Result<()> {
        for i in self.operable(designator)? {
            if matches!(self.project.components[i].kind, Kind::PushNO | Kind::PushNC) {
                self.project.components[i].actuated = false;
            }
        }
        Ok(())
    }

    /// Reset a part: release a latched E-stop or switch, switch a tripped breaker back on, replace a blown
    /// fuse, reset a tripped overload.
    pub fn reset(&mut self, designator: &str) -> Result<()> {
        let mut any = false;
        for i in 0..self.project.components.len() {
            if self.project.components[i].designator != designator {
                continue;
            }
            any = true;
            self.project.components[i].actuated = false;
            match self.project.components[i].kind {
                Kind::Fuse => self.rt.reset_fuse(&self.project, i),
                Kind::Overload | Kind::OverloadNC | Kind::OverloadNO => self.rt.reset_overload(&self.project, i),
                Kind::Mcb | Kind::Mccb => self.rt.reset_breaker(&self.project, i),
                _ if self.rt.state[i].tripped => self.rt.reset_breaker(&self.project, i),
                _ => {}
            }
        }
        if any { Ok(()) } else { Err(SimError::NoSuchPart(designator.into())) }
    }

    /// Change a part's value (e.g. an overload setting) between steps.
    pub fn set_value(&mut self, designator: &str, value: &str) {
        for c in self.project.components.iter_mut().filter(|c| c.designator == designator) {
            c.value = value.into();
        }
    }

    pub fn readings(&self) -> Vec<Reading> {
        self.project
            .components
            .iter()
            .zip(&self.rt.state)
            .map(|(c, s)| Reading { designator: c.designator.clone(), kind: c.kind, value: s.reading, rms: if s.rms != 0.0 { s.rms } else { s.reading }, energized: s.energized, closed: s.closed, tripped: s.tripped, speed: s.speed })
            .collect()
    }

    /// The first reading for a designator of a given kind.
    pub fn reading(&self, designator: &str, kind: Kind) -> Option<Reading> {
        self.readings().into_iter().find(|r| r.designator == designator && r.kind == kind)
    }

    /// A wattmeter's (or cos φ meter's) live power: active P (W), apparent S (VA) and cos φ = P / S,
    /// each averaged over about one mains cycle.
    pub fn power(&self, designator: &str) -> Option<Power> {
        let ci = self.project.components.iter().position(|c| c.designator == designator && matches!(c.kind.lib().map(|d| &d.model), Some(crate::library::Model::Meter { what, .. }) if what == "W" || what == "PF"))?;
        let s = &self.rt.state[ci];
        let p = s.extra[0];
        let apparent = s.extra[1].sqrt() * s.extra[2].sqrt();
        Some(Power { p, s: apparent, cos_phi: if apparent > 1e-9 { p / apparent } else { 0.0 } })
    }

    /// Protection trips, fuse blows and other events, oldest first.
    pub fn events(&self) -> &[String] {
        &self.rt.events
    }
}
