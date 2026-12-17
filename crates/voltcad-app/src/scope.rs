//! Bench-style oscilloscope. The solver writes every step into each channel's ring buffer; the scope reads
//! the buffers on its own refresh timer (10–60 Hz), so the display is decoupled from simulation speed.
//! The x-axis is time from the trigger point (0 … 10 × TIME/DIV), never absolute simulation time.

use crate::canvas::fmt_si;
use crate::solver::{Runtime, Trace};
use crate::theme::*;
use egui::{pos2, vec2, Align2, Color32, FontId, Pos2, RichText, Sense, Shape, Stroke, Ui};

pub const TDIVS: [f64; 14] = [50e-6, 100e-6, 200e-6, 500e-6, 1e-3, 2e-3, 5e-3, 10e-3, 20e-3, 50e-3, 100e-3, 200e-3, 500e-3, 1.0];
pub const VDIVS: [f64; 12] = [0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0];
const RATES: [f64; 4] = [10.0, 20.0, 30.0, 60.0];
const HDIV: f64 = 10.0;
const VDIV_N: f64 = 8.0;
/// Index of 100 ms/div: ROLL is offered from here up.
const ROLL_FROM: usize = 10;

#[derive(PartialEq, Clone, Copy)]
pub enum TrigMode {
    Auto,
    Normal,
    Single,
}

#[derive(PartialEq, Clone, Copy)]
pub enum Display {
    Sweep,
    Roll,
}

pub struct Channel {
    pub on: bool,
    pub vdiv: usize,
    /// Vertical position in divisions.
    pub pos: f64,
}

pub struct Scope {
    pub tdiv: usize,
    pub ch: Vec<Channel>,
    pub trig_src: usize,
    pub rising: bool,
    pub level: f64,
    pub mode: TrigMode,
    pub display: Display,
    pub rate: usize,
    pub running: bool,
    armed: bool,
    auto_pending: bool,
    last: f64,
    /// Per channel: (x seconds from the left edge, value); NaN x splits the sweep wrap.
    frame: Vec<Vec<[f64; 2]>>,
    triggered: bool,
    pub cursors: bool,
    cur: [f64; 2],
    drag: Option<usize>,
}

impl Default for Scope {
    fn default() -> Self {
        Self {
            tdiv: 6, // 5 ms/div: 2.5 cycles of 50 Hz
            ch: Vec::new(),
            trig_src: 0,
            rising: true,
            level: 0.0,
            mode: TrigMode::Auto,
            display: Display::Sweep,
            rate: 2,
            running: true,
            armed: false,
            auto_pending: true,
            last: -1.0,
            frame: Vec::new(),
            triggered: false,
            cursors: false,
            cur: [0.25, 0.75],
            drag: None,
        }
    }
}

/// Latest trigger crossing in (t_lo, t_hi], interpolated.
pub fn find_trigger(tr: &Trace, level: f64, rising: bool, t_lo: f64, t_hi: f64) -> Option<f64> {
    let hi = tr.t.partition_point(|&t| t <= t_hi);
    let lo = tr.t.partition_point(|&t| t < t_lo).max(1);
    (lo..hi).rev().find_map(|i| {
        let (a, b) = (tr.v[i - 1] as f64, tr.v[i] as f64);
        let hit = if rising { a < level && b >= level } else { a > level && b <= level };
        hit.then(|| {
            let f = if (b - a).abs() > 1e-12 { (level - a) / (b - a) } else { 0.0 };
            tr.t[i - 1] + f * (tr.t[i] - tr.t[i - 1])
        })
    })
}

/// Samples of `tr` in [t0, t1] as (t − xoff, v), thinned to about 3000 points keeping peaks.
fn window(tr: &Trace, t0: f64, t1: f64, xoff: f64) -> Vec<[f64; 2]> {
    let a = tr.t.partition_point(|&t| t < t0);
    let b = tr.t.partition_point(|&t| t <= t1);
    let n = b.saturating_sub(a);
    let step = (n / 1500).max(1);
    let mut out = Vec::with_capacity(n.min(3200));
    let mut i = a;
    while i < b {
        let j = (i + step).min(b);
        if step == 1 {
            out.push([tr.t[i] - xoff, tr.v[i] as f64]);
        } else {
            let (mut lo, mut hi) = (i, i);
            for k in i..j {
                if tr.v[k] < tr.v[lo] {
                    lo = k;
                }
                if tr.v[k] > tr.v[hi] {
                    hi = k;
                }
            }
            for k in if lo < hi { [lo, hi] } else { [hi, lo] } {
                out.push([tr.t[k] - xoff, tr.v[k] as f64]);
            }
        }
        i = j;
    }
    out
}

/// Vpp, Vrms, frequency and period of a captured trace.
pub fn measure(pts: &[[f64; 2]]) -> Option<(f64, f64, Option<f64>)> {
    let v: Vec<[f64; 2]> = pts.iter().copied().filter(|p| p[0].is_finite()).collect();
    if v.len() < 2 {
        return None;
    }
    let (mn, mx) = v.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p[1]), b.max(p[1])));
    let rms = (v.iter().map(|p| p[1] * p[1]).sum::<f64>() / v.len() as f64).sqrt();
    let mid = (mn + mx) / 2.0;
    let mut crossings = Vec::new();
    if mx - mn > 1e-9 {
        for w in v.windows(2) {
            if w[0][1] < mid && w[1][1] >= mid {
                crossings.push(w[0][0] + (mid - w[0][1]) / (w[1][1] - w[0][1]) * (w[1][0] - w[0][0]));
            }
        }
    }
    let period = (crossings.len() >= 2).then(|| (crossings[crossings.len() - 1] - crossings[0]) / (crossings.len() - 1) as f64);
    Some((mx - mn, rms, period))
}

impl Scope {
    fn reset(&mut self, traces: &[Trace]) {
        self.ch = traces.iter().map(|t| Channel { on: true, vdiv: if t.unit == "V" { 9 } else { 5 }, pos: 0.0 }).collect();
        self.frame.clear();
        self.trig_src = 0;
        self.auto_pending = true;
        self.running = true;
    }

    /// Pick VOLTS/DIV so each channel fills about 6 divisions, and put the trigger level mid-signal.
    pub fn autoset(&mut self, rt: &Runtime) {
        let w = TDIVS[self.tdiv] * HDIV;
        for (k, tr) in rt.traces.iter().enumerate() {
            let Some(&now) = tr.t.back() else { continue };
            let pts = window(tr, now - 2.0 * w, now, 0.0);
            let peak = pts.iter().fold(0.0f64, |m, p| m.max(p[1].abs()));
            if let Some(c) = self.ch.get_mut(k) {
                c.vdiv = VDIVS.iter().position(|d| peak <= 3.2 * d).unwrap_or(VDIVS.len() - 1);
                c.pos = 0.0;
            }
            if k == self.trig_src {
                let (mn, mx) = pts.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p[1]), b.max(p[1])));
                self.level = if mn < mx { (mn + mx) / 2.0 } else { 0.0 };
            }
        }
    }

    fn capture(&mut self, rt: &Runtime) {
        let w = TDIVS[self.tdiv] * HDIV;
        let Some(src) = rt.traces.get(self.trig_src).or(rt.traces.first()) else { return };
        let Some(&now) = src.t.back() else { return };
        let grab = |t0: f64, t1: f64, xoff: f64| -> Vec<Vec<[f64; 2]>> { rt.traces.iter().map(|tr| window(tr, t0, t1, xoff)).collect() };
        if self.display == Display::Roll && self.tdiv >= ROLL_FROM {
            self.frame = grab(now - w, now, now - w);
            self.triggered = false;
            return;
        }
        match find_trigger(src, self.level, self.rising, now - 3.0 * w.max(0.02), now - w) {
            Some(tt) => {
                if self.mode == TrigMode::Single {
                    if !self.armed {
                        return;
                    }
                    self.armed = false;
                    self.running = false;
                }
                self.frame = grab(tt, tt + w, tt);
                self.triggered = true;
            }
            None if self.mode == TrigMode::Auto => {
                // Free-running analog sweep: the beam draws left to right and wraps.
                let s0 = (now / w).floor() * w;
                let old = grab(now - w, s0, s0 - w);
                let new = grab(s0, now, s0);
                self.frame = old.into_iter().zip(new).map(|(mut o, n)| {
                    o.push([f64::NAN, 0.0]);
                    o.extend(n);
                    o
                }).collect();
                self.triggered = false;
            }
            None => {} // NORMAL / SINGLE: keep the last triggered picture
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, rt: Option<&Runtime>, colors: &[Color32]) {
        let Some(rt) = rt else {
            ui.label(RichText::new("PRESS PLAY TO FEED THE OSCILLOSCOPE.").monospace().color(dim()));
            return;
        };
        if self.ch.len() != rt.traces.len() {
            self.reset(&rt.traces);
        }
        if rt.traces.is_empty() {
            ui.label(RichText::new("NO CHANNELS: ADD A VOLTMETER / AMMETER OR USE THE PROBE TOOL ON A WIRE.").monospace().color(dim()));
            return;
        }
        let now = ui.input(|i| i.time);
        if self.running && now - self.last >= 1.0 / RATES[self.rate] {
            self.last = now;
            if self.auto_pending && rt.sim.t > TDIVS[self.tdiv] * HDIV * 2.0 {
                self.autoset(rt);
                self.auto_pending = false;
            }
            self.capture(rt);
        }
        let h = ui.available_height();
        let w = ui.available_width();
        if w < 680.0 {
            let plot_h = (h * 0.48).clamp(130.0, 260.0);
            self.plot(ui, vec2(w, plot_h), rt, colors);
            ui.add_space(XS);
            let rest_h = (ui.available_height()).max(80.0);
            egui::ScrollArea::vertical().id_salt("scope_ctl_mobile").max_height(rest_h).show(ui, |ui| self.controls(ui, rt, colors));
        } else {
            ui.horizontal_top(|ui| {
                let plot_w = (w / PHI).min(w - 360.0).max(300.0);
                self.plot(ui, vec2(plot_w, h), rt, colors);
                ui.add_space(S);
                ui.vertical(|ui| {
                    egui::ScrollArea::vertical().id_salt("scope_ctl").max_height(h).show(ui, |ui| self.controls(ui, rt, colors));
                });
            });
        }
    }

    fn plot(&mut self, ui: &mut Ui, size: egui::Vec2, rt: &Runtime, colors: &[Color32]) {
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 4.0, deep());
        let g = rect.shrink2(vec2(10.0, 18.0));
        let (dx, dy) = (g.width() / HDIV as f32, g.height() / VDIV_N as f32);
        for k in 0..=HDIV as usize {
            let x = g.left() + k as f32 * dx;
            p.line_segment([pos2(x, g.top()), pos2(x, g.bottom())], Stroke::new(1.0, if k == 5 { dim() } else { faint() }));
        }
        for k in 0..=VDIV_N as usize {
            let y = g.top() + k as f32 * dy;
            p.line_segment([pos2(g.left(), y), pos2(g.right(), y)], Stroke::new(1.0, if k == 4 { dim() } else { faint() }));
        }
        for k in 0..=(HDIV as usize * 5) {
            let x = g.left() + k as f32 * dx / 5.0;
            p.line_segment([pos2(x, g.center().y - 3.0), pos2(x, g.center().y + 3.0)], Stroke::new(1.0, dim()));
        }
        let w = TDIVS[self.tdiv] * HDIV;
        let to_px = |x: f64, v: f64, c: &Channel| pos2(g.left() + (x / w) as f32 * g.width(), g.center().y - ((v / VDIVS[c.vdiv] + c.pos) as f32) * dy);
        let clip = p.with_clip_rect(g);
        for (k, pts) in self.frame.iter().enumerate() {
            let Some(c) = self.ch.get(k).filter(|c| c.on) else { continue };
            let col = colors.get(k).copied().unwrap_or(ink());
            for run in pts.split(|q| q[0].is_nan()) {
                let line: Vec<Pos2> = run.iter().map(|q| to_px(q[0], q[1], c)).collect();
                if line.len() > 1 {
                    clip.add(Shape::line(line, Stroke::new(1.6, col)));
                }
            }
            // channel ground marker on the left edge
            let y0 = to_px(0.0, 0.0, c).y.clamp(g.top(), g.bottom());
            p.text(pos2(rect.left() + 1.0, y0), Align2::LEFT_CENTER, format!("{}", k + 1), FontId::monospace(9.0), col);
        }
        // trigger level and trigger point
        if let Some(c) = self.ch.get(self.trig_src) {
            let y = to_px(0.0, self.level, c).y.clamp(g.top(), g.bottom());
            let col = colors.get(self.trig_src).copied().unwrap_or(ink());
            p.add(Shape::convex_polygon(vec![pos2(g.right() + 9.0, y - 5.0), pos2(g.right() + 1.0, y), pos2(g.right() + 9.0, y + 5.0)], col, Stroke::NONE));
            if self.display == Display::Sweep {
                p.add(Shape::convex_polygon(vec![pos2(g.left() - 5.0, g.top() - 9.0), pos2(g.left() + 5.0, g.top() - 9.0), pos2(g.left(), g.top() - 2.0)], col, Stroke::NONE));
            }
        }
        // time labels (relative to the trigger point)
        for k in (0..=HDIV as usize).step_by(2) {
            let x = g.left() + k as f32 * dx;
            p.text(pos2(x, g.bottom() + 9.0), Align2::CENTER_CENTER, fmt_si(k as f64 * TDIVS[self.tdiv], "s"), FontId::monospace(9.0), dim());
        }
        let state = if !self.running { "STOP" } else if self.display == Display::Roll && self.tdiv >= ROLL_FROM { "ROLL" } else if self.triggered { "TRIG'D" } else if self.mode == TrigMode::Auto { "AUTO" } else { "WAIT" };
        p.text(g.left_top() + vec2(4.0, -9.0), Align2::LEFT_CENTER, format!("{state}   {}/DIV", fmt_si(TDIVS[self.tdiv], "s")), FontId::monospace(T_CAPTION), ink());
        // cursors
        if self.cursors {
            if resp.drag_started()
                && let Some(h) = resp.interact_pointer_pos() {
                    let f = ((h.x - g.left()) / g.width()) as f64;
                    self.drag = Some(if (f - self.cur[0]).abs() <= (f - self.cur[1]).abs() { 0 } else { 1 });
                }
            if let (Some(i), Some(h)) = (self.drag, resp.interact_pointer_pos()) {
                self.cur[i] = (((h.x - g.left()) / g.width()) as f64).clamp(0.0, 1.0);
            }
            if resp.drag_stopped() {
                self.drag = None;
            }
            for (i, f) in self.cur.iter().enumerate() {
                let x = g.left() + *f as f32 * g.width();
                p.extend(Shape::dashed_line(&[pos2(x, g.top()), pos2(x, g.bottom())], Stroke::new(1.0, ink()), 5.0, 4.0));
                p.text(pos2(x + 3.0, g.top() + 8.0), Align2::LEFT_CENTER, format!("C{}", i + 1), FontId::monospace(9.0), ink());
            }
        }
        let _ = rt;
    }

    fn value_at(&self, ch: usize, x: f64) -> Option<f64> {
        let pts = self.frame.get(ch)?;
        pts.windows(2).find(|w| w[0][0].is_finite() && w[1][0].is_finite() && w[0][0] <= x && x <= w[1][0]).map(|w| {
            let f = if w[1][0] > w[0][0] { (x - w[0][0]) / (w[1][0] - w[0][0]) } else { 0.0 };
            w[0][1] + f * (w[1][1] - w[0][1])
        })
    }

    fn controls(&mut self, ui: &mut Ui, rt: &Runtime, colors: &[Color32]) {
        let lbl = |s: &str| RichText::new(s).monospace().size(T_CAPTION).color(dim());
        let small = |s: String| RichText::new(s).monospace().size(T_CAPTION);
        ui.horizontal_wrapped(|ui| {
            if ui.add(egui::Button::selectable(self.running, small("RUN/STOP".into()))).clicked() {
                self.running = !self.running;
            }
            if ui.add(egui::Button::selectable(self.mode == TrigMode::Single && self.armed, small("SINGLE".into()))).clicked() {
                self.mode = TrigMode::Single;
                self.armed = true;
                self.running = true;
            }
            if ui.button(small("AUTOSET".into())).clicked() {
                self.autoset(rt);
            }
            egui::ComboBox::from_id_salt("rate").width(70.0).selected_text(small(format!("{} Hz", RATES[self.rate]))).show_ui(ui, |ui| {
                for (i, r) in RATES.iter().enumerate() {
                    ui.selectable_value(&mut self.rate, i, small(format!("{r} Hz")));
                }
            });
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(lbl("TIME/DIV"));
            if ui.small_button("◀").clicked() && self.tdiv > 0 {
                self.tdiv -= 1;
            }
            ui.label(small(fmt_si(TDIVS[self.tdiv], "s")));
            if ui.small_button("▶").clicked() && self.tdiv + 1 < TDIVS.len() {
                self.tdiv += 1;
            }
            ui.add_space(XS);
            ui.selectable_value(&mut self.display, Display::Sweep, small("SWEEP".into()));
            ui.add_enabled_ui(self.tdiv >= ROLL_FROM, |ui| ui.selectable_value(&mut self.display, Display::Roll, small("ROLL".into())))
                .response
                .on_disabled_hover_text("ROLL is for 100 ms/div and slower");
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(lbl("TRIG"));
            egui::ComboBox::from_id_salt("tsrc").width(90.0).selected_text(small(format!("CH{}", self.trig_src + 1))).show_ui(ui, |ui| {
                for (k, tr) in rt.traces.iter().enumerate() {
                    ui.selectable_value(&mut self.trig_src, k, small(format!("CH{} {}", k + 1, tr.name.to_uppercase())));
                }
            });
            ui.selectable_value(&mut self.rising, true, small("↑".into()));
            ui.selectable_value(&mut self.rising, false, small("↓".into()));
            for (m, s) in [(TrigMode::Auto, "AUTO"), (TrigMode::Normal, "NORM"), (TrigMode::Single, "SINGLE")] {
                if ui.selectable_label(self.mode == m, small(s.into())).clicked() {
                    self.mode = m;
                    self.armed = m == TrigMode::Single;
                    self.running = true;
                }
            }
        });
        if let Some(c) = self.ch.get(self.trig_src) {
            let span = 4.0 * VDIVS[c.vdiv];
            ui.horizontal_wrapped(|ui| {
                ui.label(lbl("LEVEL"));
                ui.add(egui::Slider::new(&mut self.level, -span..=span).show_value(true).custom_formatter(|v, _| fmt_si(v, rt.traces[self.trig_src].unit)));
            });
        }
        ui.separator();
        for (k, tr) in rt.traces.iter().enumerate() {
            let col = colors.get(k).copied().unwrap_or(ink());
            let c = &mut self.ch[k];
            ui.horizontal_wrapped(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                ui.painter().rect_filled(r, 2.0, col);
                ui.checkbox(&mut c.on, small(format!("CH{} {}", k + 1, tr.name.to_uppercase())));
            });
            ui.horizontal_wrapped(|ui| {
                ui.add_space(L);
                if ui.small_button("◀").clicked() && c.vdiv > 0 {
                    c.vdiv -= 1;
                }
                ui.label(small(format!("{}/DIV", fmt_si(VDIVS[c.vdiv], tr.unit))));
                if ui.small_button("▶").clicked() && c.vdiv + 1 < VDIVS.len() {
                    c.vdiv += 1;
                }
                ui.label(lbl("POS"));
                ui.add(egui::DragValue::new(&mut c.pos).range(-4.0..=4.0).speed(0.05).suffix(" div"));
            });
            if let Some((vpp, vrms, per)) = self.frame.get(k).and_then(|f| measure(f)) {
                let freq = per.map_or("—".to_string(), |t| fmt_si(1.0 / t, "Hz"));
                let period = per.map_or("—".to_string(), |t| fmt_si(t, "s"));
                ui.label(RichText::new(format!("   PP {}  RMS {}  F {}  T {}", fmt_si(vpp, tr.unit), fmt_si(vrms, tr.unit), freq, period)).monospace().size(T_CAPTION).color(col));
            }
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.cursors, small("CURSORS".into()));
            if self.cursors {
                let w = TDIVS[self.tdiv] * HDIV;
                let (x1, x2) = (self.cur[0] * w, self.cur[1] * w);
                let dt = (x2 - x1).abs();
                let dv = self.value_at(self.trig_src, x2).zip(self.value_at(self.trig_src, x1)).map(|(a, b)| a - b);
                let unit = rt.traces.get(self.trig_src).map_or("V", |t| t.unit);
                ui.label(small(format!("ΔT {}  1/ΔT {}  ΔV {}", fmt_si(dt, "s"), if dt > 0.0 { fmt_si(1.0 / dt, "Hz") } else { "—".into() }, dv.map_or("—".into(), |v| fmt_si(v, unit)))));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::netlist;

    #[test]
    fn triggered_sine_is_stable_and_measured() {
        let p = crate::examples::dol_starter();
        let nl = netlist::build(&p);
        let mut rt = Runtime::new(&p, &nl, &[]);
        for _ in 0..1000 {
            rt.step(&p); // 200 ms of 50 Hz
        }
        let k = rt.traces.iter().position(|t| t.name.starts_with("P1")).unwrap();
        let tr = &rt.traces[k];
        let now = *tr.t.back().unwrap();
        let w = TDIVS[6] * HDIV;
        let a = find_trigger(tr, 0.0, true, now - 3.0 * w, now - w).unwrap();
        // A later search lands on the same phase: one or more whole periods apart.
        let b = find_trigger(tr, 0.0, true, now - 3.0 * w, a - 0.001).unwrap();
        assert!(((a - b) / 0.02 - ((a - b) / 0.02).round()).abs() < 0.02, "trigger points {a} {b}");
        let (vpp, vrms, per) = measure(&window(tr, a, a + w, a)).unwrap();
        assert!((vrms - 230.9).abs() < 8.0, "rms {vrms}");
        assert!((vpp - 2.0 * 326.6).abs() < 20.0, "pp {vpp}");
        assert!((per.unwrap() - 0.02).abs() < 0.0005, "period {per:?}");
    }
}
