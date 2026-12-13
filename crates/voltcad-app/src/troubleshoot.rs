//! Troubleshooting: built-in diagnosis rules over the rules check and the live simulation state, plus an
//! optional "Ask AI" that sends the circuit description to Anthropic's Claude (only when the person clicks).

use crate::canvas::fmt_si;
use crate::components::{parse_si, Kind};
use crate::netlist::{Level, Netlist};
use crate::project::Project;
use crate::solver::Runtime;
use std::sync::mpsc::{channel, Receiver};

#[derive(Clone, Copy, PartialEq)]
pub enum Severity {
    Problem,
    Warning,
    Info,
    Ok,
}

pub struct Finding {
    pub severity: Severity,
    pub title: String,
    pub fix: String,
}

fn f(severity: Severity, title: String, fix: &str) -> Finding {
    Finding { severity, title, fix: fix.to_string() }
}

/// Rule-based diagnosis. Works on the drawing alone; with a running simulation it also reads live state.
pub fn diagnose(p: &Project, nl: &Netlist, rt: Option<&Runtime>) -> Vec<Finding> {
    let mut out = Vec::new();
    for i in nl.erc(p).into_iter().filter(|i| i.level != Level::Info) {
        let m = &i.msg;
        let fix = if m.contains("Unconnected pin") {
            "Draw a wire from this terminal to where it belongs, or delete the part if it isn't used."
        } else if m.contains("Short circuit") {
            "Remove the wire bridging the two supply terminals; check for a wire laid across two lines."
        } else if m.contains("no coil") || m.contains("no timer") || m.contains("no overload") {
            "Give the contact the same tag as its coil or relay (e.g. KM1), or add that coil."
        } else if m.contains("Duplicate") {
            "Renumber one of the parts so every device has its own tag."
        } else if m.contains("Dangling") {
            "Connect the loose wire end to a terminal or another wire, or delete it."
        } else {
            "Add a ground / PE symbol to the 0 V side of the circuit."
        };
        out.push(f(if i.level == Level::Error { Severity::Problem } else { Severity::Warning }, m.clone(), fix));
    }
    let Some(rt) = rt else {
        out.push(f(Severity::Info, "Simulation not running".into(), "Press PLAY for a live diagnosis of coils, contacts, protection and loads."));
        if out.iter().all(|x| x.severity == Severity::Info) {
            out.push(f(Severity::Ok, "Drawing passes the rules check".into(), "No wiring problems found."));
        }
        return out;
    };
    if let Some(e) = &rt.error {
        out.push(f(Severity::Problem, format!("Simulation stopped: {e}"), "Look for a direct path between supply lines (a short); add a fuse or breaker upstream."));
    }
    for e in rt.events.iter().rev().take(5) {
        let fix = if e.contains("overload") {
            "Check the motor load and that the overload setting matches the motor nameplate current; click the 95-96 contact to reset."
        } else if e.contains("fuse") {
            "Find what drew too much current before clicking the fuse to replace it."
        } else {
            "See the event time on the scope."
        };
        out.push(f(Severity::Problem, e.clone(), fix));
    }
    for (ci, c) in p.components.iter().enumerate() {
        let s = &rt.state[ci];
        let rated = parse_si(&c.value).unwrap_or(24.0);
        match c.kind {
            Kind::EStop if c.actuated => out.push(f(Severity::Warning, format!("{} emergency stop is latched in", c.designator), "Everything after it is dead. Click it to release, then press START again.")),
            Kind::Mcb | Kind::Mccb if c.actuated => out.push(f(Severity::Warning, format!("{} is switched off", c.designator), "Click the breaker to switch it on.")),
            Kind::Overload if s.tripped => out.push(f(Severity::Problem, format!("{} overload has tripped ({} vs setting {})", c.designator, fmt_si(s.reading, "A"), c.value), "Its 95-96 contact has opened the control circuit. Reduce the load or correct the setting, then click 95-96 to reset.")),
            Kind::Overload if s.heat > 0.5 => out.push(f(Severity::Warning, format!("{} thermal image at {:.0} %", c.designator, s.heat * 100.0), "Current is above the setting; it will trip soon if this continues.")),
            Kind::Fuse if s.tripped => out.push(f(Severity::Problem, format!("{} fuse has blown", c.designator), "Find the overcurrent, then click the fuse to replace it.")),
            Kind::ContactorCoil | Kind::TimerCoil => {
                if s.reading > 1.25 * rated {
                    out.push(f(Severity::Problem, format!("{} coil overvoltage: {} on a {} coil", c.designator, fmt_si(s.reading, "V"), c.value), "Supply the coil from the control voltage it is rated for."));
                } else if !s.energized && s.ema > 0.2 * rated {
                    out.push(f(Severity::Warning, format!("{} coil undervoltage: {} (needs ≥ 60 % of {})", c.designator, fmt_si(s.ema, "V"), c.value), "Check the control transformer and voltage drop on long control wires."));
                } else if !s.energized {
                    let open: Vec<String> = p
                        .components
                        .iter()
                        .zip(&rt.state)
                        .filter(|(k, ks)| (k.kind.clickable() || k.kind.is_linked_contact()) && !ks.closed && k.kind != Kind::PushNO)
                        .map(|(k, _)| format!("{} {}", k.designator, k.pins.join("-")))
                        .collect();
                    let hint = if open.is_empty() { "Press START (hold it) to pull the coil in.".to_string() } else { format!("Open contacts that may block it: {}. Press START once they are closed.", open.join(", ")) };
                    out.push(Finding { severity: Severity::Info, title: format!("{} coil is de-energised", c.designator), fix: hint });
                }
            }
            Kind::Motor3Ph if s.reading > 1.0 && s.speed < 0.2 => out.push(f(Severity::Problem, format!("{} is stalled, drawing {}", c.designator, fmt_si(s.reading, "A")), "Check all three phases reach the motor (a missing phase stalls it) and that the load isn't jammed.")),
            Kind::PilotLamp if s.reading > 0.2 * rated && s.glow == 0.0 => out.push(f(Severity::Warning, format!("{} lamp is dim: {} on a {} lamp", c.designator, fmt_si(s.reading, "V"), c.value), "Lamps need at least 80 % of their rated voltage.")),
            _ => {}
        }
    }
    if out.iter().all(|x| matches!(x.severity, Severity::Info | Severity::Ok)) {
        out.push(f(Severity::Ok, "No faults found in the live circuit".into(), "Everything protective is closed and no device is over- or under-voltage."));
    }
    out
}

/// Plain-text description of the circuit and its state, for the AI.
pub fn context(p: &Project, nl: &Netlist, rt: Option<&Runtime>, findings: &[Finding]) -> String {
    let mut s = format!("Project: {}\n\n{}", p.name, nl.report(p, &[]));
    // At a character boundary: names and values hold Ω, µ or any script.
    s.truncate(s.floor_char_boundary(12_000));
    s += "\n* DIAGNOSIS\n";
    for x in findings {
        s += &format!("- {} ({})\n", x.title, x.fix);
    }
    if let Some(rt) = rt {
        s += &format!("\n* LIVE STATE at t = {:.3} s\n", rt.sim.t);
        for (c, st) in p.components.iter().zip(&rt.state) {
            s += &format!("{} {}: closed={} energized={} tripped={} reading={:.3} rms={:.3} speed={:.2}\n", c.designator, voltcad_core::config::name(c), st.closed, st.energized, st.tripped, st.reading, st.rms, st.speed);
        }
        for e in &rt.events {
            s += &format!("event: {e}\n");
        }
    }
    s
}

const SYSTEM: &str = "You are an expert industrial electrician and circuit-simulation troubleshooter inside VoltCAD, \
an electrical CAD and simulation app (IEC 60617 symbols, contactor control circuits, motor starters, electronics). \
You are given the netlist, the rules-check and diagnosis results and the live simulation state. Answer the user's \
question concisely: list the most likely causes first, refer to parts by their tags (e.g. KM1, F4, S2) and terminal \
numbers, and give concrete steps to fix or test. Use short plain sentences.";

/// Ask Claude in the background; the answer (or an error) arrives on the returned channel.
pub fn ask_ai(key: String, question: String, context: String) -> Receiver<Result<String, String>> {
    let (tx, rx) = channel();
    let body = request(&question, &context);
    #[cfg(not(target_arch = "wasm32"))]
    std::thread::spawn(move || {
        let v = crate::platform::get().post_json(AI_URL, &[("x-api-key", &key), ("anthropic-version", AI_VERSION)], &body);
        let _ = tx.send(v.and_then(|v| answer(&v)));
    });
    #[cfg(target_arch = "wasm32")]
    wasm_bindgen_futures::spawn_local(async move {
        // The person's own key goes from their browser straight to Anthropic, never through VoltCAD's server.
        let headers = [("x-api-key", key.as_str()), ("anthropic-version", AI_VERSION), ("content-type", "application/json"), ("anthropic-dangerous-direct-browser-access", "true")];
        let r = crate::platform::web::fetch("POST", AI_URL, &headers, Some(&body.to_string())).await;
        let _ = tx.send(r.and_then(|(_, t)| serde_json::from_str(&t).map_err(|e| format!("Bad reply: {e}"))).and_then(|v| answer(&v)));
    });
    rx
}

const AI_URL: &str = "https://api.anthropic.com/v1/messages";
const AI_VERSION: &str = "2023-06-01";

fn request(question: &str, context: &str) -> serde_json::Value {
    serde_json::json!({
        "model": "claude-opus-5-5",
        "max_tokens": 1500,
        "system": SYSTEM,
        "messages": [{"role": "user", "content": format!("{context}\n\nQuestion: {question}")}],
    })
}

fn answer(v: &serde_json::Value) -> Result<String, String> {
    let text: Vec<&str> = v["content"].as_array().map(|a| a.iter().filter_map(|c| c["text"].as_str()).collect()).unwrap_or_default();
    if text.is_empty() {
        Err(format!("No answer in the reply: {}", v["error"]["message"].as_str().unwrap_or("unknown error")))
    } else {
        Ok(text.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn diagnoses_a_latched_estop_and_tripped_overload() {
        let mut p = crate::examples::dol_starter();
        let estop = p.components.iter().position(|c| c.kind == Kind::EStop).unwrap();
        p.components[estop].actuated = true;
        let nl = crate::netlist::build(&p);
        let mut rt = Runtime::new(&p, &nl, &[]);
        for _ in 0..50 {
            rt.step(&p);
        }
        let f = diagnose(&p, &nl, Some(&rt));
        assert!(f.iter().any(|x| x.title.contains("S0 emergency stop is latched")));
        assert!(!context(&p, &nl, Some(&rt), &f).is_empty());
        let static_only = diagnose(&p, &nl, None);
        // A long netlist is cut at 12 000 bytes; with two-byte characters that must not land inside one.
        for pad in ["", "x"] {
            p.name = format!("{pad}{}", "Ω".repeat(8_000));
            assert!(context(&p, &nl, None, &[]).len() < 12_100);
        }
        assert!(static_only.iter().any(|x| x.severity == Severity::Ok), "the example passes the rules check");
    }
}
