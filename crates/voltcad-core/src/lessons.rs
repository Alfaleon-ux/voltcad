//! Built-in lessons (data only): concept, definition, types, applications, wiring, troubleshooting, quiz.

use serde::Deserialize;
use std::sync::OnceLock;

#[derive(Deserialize)]
pub struct Trouble {
    pub symptom: String,
    pub cause: String,
    pub check: String,
}

#[derive(Deserialize)]
pub struct Question {
    pub q: String,
    pub options: Vec<String>,
    pub answer: usize,
}

#[derive(Deserialize)]
pub struct Lesson {
    pub id: String,
    pub group: String,
    pub title: String,
    pub example: String,
    pub concept: String,
    pub definition: String,
    pub types: Vec<String>,
    pub applications: Vec<String>,
    pub wiring: Vec<String>,
    pub trouble: Vec<Trouble>,
    pub quiz: Vec<Question>,
}

pub fn lessons() -> &'static [Lesson] {
    static L: OnceLock<Vec<Lesson>> = OnceLock::new();
    // The file is compiled in, so a parse failure is a build-time bug caught by the test below.
    L.get_or_init(|| serde_json::from_str(include_str!("lessons/lessons.json")).unwrap_or_default())
}


/// How many quiz answers are right.
pub fn score(l: &Lesson, answers: &[Option<usize>]) -> usize {
    l.quiz.iter().zip(answers).filter(|(q, a)| **a == Some(q.answer)).count()
}


/// A hidden fault for a "learning from event" case.
#[derive(Deserialize, Clone, Debug)]
pub struct Fault {
    /// loose (wire off a terminal), lift (part off its terminals), value (wrong setting), swap_phases, bridge.
    pub kind: String,
    /// The designator the learner has to find.
    pub target: String,
    #[serde(default)]
    pub pin: String,
    /// Part kind (e.g. "AuxNO") when several parts share the designator.
    #[serde(default)]
    pub part: String,
    #[serde(default)]
    pub value: String,
}

/// A "learning from event" case: what was seen, why, what to do, and the fault that reproduces it.
#[derive(Deserialize, Clone, Debug)]
pub struct Case {
    pub id: String,
    pub title: String,
    pub lesson: String,
    pub example: String,
    /// 1 = Junior, 2 = Technician, 3 = Senior.
    pub level: u8,
    pub symptom: String,
    pub root_cause: String,
    pub action: String,
    pub fault: Fault,
    pub callout: String,
}

pub fn cases() -> &'static [Case] {
    static C: OnceLock<Vec<Case>> = OnceLock::new();
    C.get_or_init(|| serde_json::from_str(include_str!("lessons/cases.json")).unwrap_or_default())
}

/// Difficulty of a lesson: parts are Junior, circuits Technician, drives and PLC wiring Senior.
pub fn level(l: &Lesson) -> u8 {
    match (l.group.as_str(), l.id.as_str()) {
        ("component", _) => 1,
        (_, "vfd" | "soft_starter" | "sensor_plc" | "star_delta") => 3,
        _ => 2,
    }
}

use crate::project::{Project, Wire};

/// The parts a fault is about (designator, and kind / value when given); the first one carries it.
pub fn targets(p: &Project, f: &Fault) -> Vec<usize> {
    p.components
        .iter()
        .enumerate()
        .filter(|(_, c)| c.designator == f.target && (f.part.is_empty() || format!("{:?}", c.kind) == f.part) && (f.kind != "loose" || f.value.is_empty() || c.value == f.value))
        .map(|(i, _)| i)
        .collect()
}

/// Put the case's fault into a copy of its circuit. Errors say what couldn't be found.
pub fn inject(p: &mut Project, f: &Fault) -> Result<(), String> {
    let t = targets(p, f);
    let first = *t.first().ok_or_else(|| format!("no part {} in the circuit", f.target))?;
    match f.kind.as_str() {
        "loose" => {
            let c = &p.components[first];
            let k = c.pins.iter().position(|x| *x == f.pin).ok_or_else(|| format!("{} has no terminal {}", f.target, f.pin))?;
            let at = c.pin_pos(k);
            let before = p.wires.len();
            p.wires.retain(|w| {
                let pts = w.pts();
                !(pts.first().is_some_and(|q| q.distance(at) < 0.5) || pts.last().is_some_and(|q| q.distance(at) < 0.5))
            });
            if p.wires.len() == before {
                return Err(format!("no wire on {}:{}", f.target, f.pin));
            }
        }
        "value" => p.components[first].value = f.value.clone(),
        // The part sits just off its terminals: both connections are open (wires off / block loose).
        "lift" => p.components[first].pos[0] += 12.0,
        "bridge" => {
            let c = &p.components[first];
            let (a, b) = (c.pin_pos(0), c.pin_pos(1));
            let mut w = Wire::new(vec![a, b]);
            w.sheet = c.sheet;
            p.wires.push(w);
        }
        "swap_phases" => {
            // Swap where the first and third poles are fed from (two vertical drops from the rails).
            let c = &p.components[first];
            let (a, b) = (c.pin_pos(0), c.pin_pos(2));
            let find = |at: crate::geom::Pos2| p.wires.iter().position(|w| w.pts().last().is_some_and(|q| q.distance(at) < 0.5) || w.pts().first().is_some_and(|q| q.distance(at) < 0.5));
            let (Some(wa), Some(wb)) = (find(a), find(b)) else { return Err(format!("no supply wires on {}", f.target)) };
            let far = |wi: usize, pin: crate::geom::Pos2| {
                let pts = p.wires[wi].pts();
                if pts[0].distance(pin) < 0.5 { (pts.len() - 1, *pts.last().unwrap()) } else { (0, pts[0]) }
            };
            let ((ia, fa), (ib, fb)) = (far(wa, a), far(wb, b));
            p.wires[wa].points[ia] = [fa.x, fb.y];
            p.wires[wb].points[ib] = [fb.x, fa.y];
        }
        other => return Err(format!("unknown fault kind {other}")),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lessons_cover_every_requested_circuit_and_have_valid_quizzes() {
        let l = lessons();
        for id in ["dol", "star_delta", "forward_reverse", "interlock", "latching", "timer_circuits", "soft_starter", "vfd", "sensor_plc", "control_transformer", "estop"] {
            assert!(l.iter().any(|x| x.id == id), "missing lesson {id}");
        }
        for x in l {
            assert!(!x.quiz.is_empty() && !x.trouble.is_empty(), "{} needs a quiz and troubleshooting", x.id);
            assert!(x.quiz.iter().all(|q| q.answer < q.options.len()), "{} has an answer out of range", x.id);
            assert!(crate::examples::by_id(&x.example).is_some(), "{} example {} missing", x.id, x.example);
            assert_eq!(score(x, &x.quiz.iter().map(|q| Some(q.answer)).collect::<Vec<_>>()), x.quiz.len());
        }
    }

    #[test]
    fn every_case_injects_its_fault_and_names_a_real_part() {
        assert!(cases().len() >= 8);
        for c in cases() {
            let mut p = crate::examples::by_id(&c.example).unwrap_or_else(|| panic!("{} example", c.id));
            let before = p.to_json();
            inject(&mut p, &c.fault).unwrap_or_else(|e| panic!("{}: {e}", c.id));
            assert_ne!(p.to_json(), before, "{} changes the circuit", c.id);
            assert!(p.components.iter().any(|x| x.designator == c.fault.target), "{} target exists", c.id);
            assert!(lessons().iter().any(|l| l.id == c.lesson), "{} links lesson {}", c.id, c.lesson);
        }
    }

    #[test]
    fn loose_seal_in_stops_km1_latching() {
        let c = cases().iter().find(|c| c.id == "LFE-084").unwrap();
        let mut p = crate::examples::dol_starter();
        inject(&mut p, &c.fault).unwrap();
        let mut sim = crate::sim::Sim::new(&p).unwrap();
        sim.press("S2").unwrap();
        sim.step(0.06).unwrap();
        sim.release("S2").unwrap();
        sim.step(0.1).unwrap();
        assert!(!sim.reading("KM1", crate::components::Kind::ContactorCoil).unwrap().energized, "no seal-in, no latch");
    }
}

