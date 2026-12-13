//! Built-in lessons (data only): concept, definition, types, applications, wiring, troubleshooting. Quiz banks live in `lessons/quiz/<id>.json`.

use serde::Deserialize;
use std::sync::OnceLock;

#[derive(Deserialize)]
pub struct Trouble {
    pub symptom: String,
    pub cause: String,
    pub check: String,
}

/// One quiz question: the right answer `a`, three wrong ones `x`, why, and an optional glossary source key.
#[derive(Deserialize)]
pub struct Question {
    pub q: String,
    pub a: String,
    pub x: Vec<String>,
    pub why: String,
    #[serde(default)]
    pub src: Option<String>,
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
}

pub fn lessons() -> &'static [Lesson] {
    static L: OnceLock<Vec<Lesson>> = OnceLock::new();
    // The file is compiled in, so a parse failure is a build-time bug caught by the test below.
    L.get_or_init(|| serde_json::from_str(include_str!("lessons/lessons.json")).unwrap_or_default())
}


macro_rules! banks {
    ($($id:literal),*) => { [$(($id, include_str!(concat!("lessons/quiz/", $id, ".json")))),*] };
}

const BANKS: [(&str, &str); 18] = banks!("dol", "star_delta", "forward_reverse", "interlock", "latching", "timer_circuits", "soft_starter", "vfd", "sensor_plc", "control_transformer", "estop", "contactor", "overload", "breaker", "fuse", "pushbutton", "prox_sensor", "rc");

/// The question bank of a lesson (empty for an unknown id).
pub fn bank(lesson_id: &str) -> &'static [Question] {
    static B: OnceLock<Vec<(&str, Vec<Question>)>> = OnceLock::new();
    let all = B.get_or_init(|| BANKS.iter().map(|(id, raw)| (*id, serde_json::from_str(raw).unwrap_or_default())).collect());
    all.iter().find(|(id, _)| *id == lesson_id).map_or(&[], |(_, v)| v)
}

/// Questions per round, and the share of a round that has to be right for the lesson to count as done.
pub const ROUND: usize = 10;

pub fn passed(right: usize, asked: usize) -> bool {
    asked > 0 && right * 5 >= asked * 4
}

/// splitmix64: tiny, and good enough to shuffle a quiz.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed)
    }
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// Fisher-Yates. The modulo bias is below 2^-50 for these lengths.
    pub fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            v.swap(i, (self.next() % (i as u64 + 1)) as usize);
        }
    }
}

/// A lesson's questions in shuffled order: nothing repeats until every question has been dealt.
#[derive(Default)]
pub struct Deck {
    order: Vec<usize>,
    next: usize,
}

impl Deck {
    /// The next `n` question numbers of a bank of `len`.
    pub fn draw(&mut self, len: usize, n: usize, rng: &mut Rng) -> Vec<usize> {
        let mut out = Vec::new();
        while out.len() < n.min(len) {
            if self.next >= self.order.len() || self.order.len() != len {
                self.order = (0..len).collect();
                rng.shuffle(&mut self.order);
                self.next = 0;
            }
            let i = self.order[self.next];
            self.next += 1;
            if !out.contains(&i) {
                out.push(i); // a reshuffle in mid-round can repeat one of this round's questions
            }
        }
        out
    }
}

/// A question with its four options in a fresh order; `right` is where the answer landed.
#[derive(Clone)]
pub struct Asked {
    pub q: &'static Question,
    pub options: Vec<&'static str>,
    pub right: usize,
}

pub fn ask(q: &'static Question, rng: &mut Rng) -> Asked {
    let mut options: Vec<&str> = std::iter::once(q.a.as_str()).chain(q.x.iter().map(String::as_str)).collect();
    rng.shuffle(&mut options);
    let right = options.iter().position(|o| *o == q.a).unwrap_or(0);
    Asked { q, options, right }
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
    fn lessons_cover_every_requested_circuit() {
        let l = lessons();
        for id in ["dol", "star_delta", "forward_reverse", "interlock", "latching", "timer_circuits", "soft_starter", "vfd", "sensor_plc", "control_transformer", "estop"] {
            assert!(l.iter().any(|x| x.id == id), "missing lesson {id}");
        }
        for x in l {
            assert!(!x.trouble.is_empty(), "{} needs troubleshooting", x.id);
            assert!(crate::examples::by_id(&x.example).is_some(), "{} example {} missing", x.id, x.example);
            assert!(BANKS.iter().any(|b| b.0 == x.id), "{} has no quiz bank", x.id);
        }
    }

    /// Needs the quiz banks to be written (100 questions per lesson).
    #[test]
    fn every_bank_is_big_clean_and_cited() {
        for x in lessons() {
            let b = bank(&x.id);
            assert!(b.len() >= 100, "{} has {} questions", x.id, b.len());
            let mut texts: Vec<_> = b.iter().map(|q| q.q.as_str()).collect();
            texts.sort();
            texts.dedup();
            assert_eq!(texts.len(), b.len(), "{} repeats a question", x.id);
            for q in b {
                let mut all: Vec<_> = q.x.iter().chain([&q.a]).collect();
                all.sort();
                all.dedup();
                assert!(q.x.len() == 3 && all.len() == 4, "{}: {:?} needs 3 distinct wrong options", x.id, q.q);
                assert!(q.src.as_ref().is_none_or(|k| crate::glossary::reference(k).is_some()), "{}: unknown src in {:?}", x.id, q.q);
            }
        }
    }

    #[test]
    fn deck_never_repeats_until_used_up_and_seeds_differ() {
        let deal = |seed| {
            let (mut d, mut r) = (Deck::default(), Rng::new(seed));
            (0..4).flat_map(|_| d.draw(20, 5, &mut r)).collect::<Vec<_>>()
        };
        let a = deal(1);
        let mut sorted = a.clone();
        sorted.sort();
        assert_eq!(sorted, (0..20).collect::<Vec<_>>(), "four rounds of five use each of 20 once");
        assert_ne!(a, deal(2));
        assert_eq!(a, deal(1));
        // Ten out of twelve, twice: the second round wraps, with no repeat inside it.
        let (mut d, mut r) = (Deck::default(), Rng::new(7));
        d.draw(12, 10, &mut r);
        let mut second = d.draw(12, 10, &mut r);
        second.sort();
        second.dedup();
        assert_eq!(second.len(), 10);
    }

    #[test]
    fn shuffled_options_keep_the_right_answer() {
        let q: &'static Question = Box::leak(Box::new(Question { q: "?".into(), a: "yes".into(), x: vec!["no".into(), "maybe".into(), "later".into()], why: String::new(), src: None }));
        let mut r = Rng::new(3);
        let mut places = [0; 4];
        for _ in 0..200 {
            let a = ask(q, &mut r);
            assert_eq!(a.options[a.right], "yes");
            places[a.right] += 1;
        }
        assert!(places.iter().all(|n| *n > 20), "the answer moves around: {places:?}");
    }

    #[test]
    fn eighty_percent_passes() {
        assert!(passed(8, 10) && passed(10, 10) && !passed(7, 10) && !passed(0, 0));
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

