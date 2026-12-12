//! Modified Nodal Analysis engine: DC operating point and transient (Backward Euler / Trapezoidal),
//! Newton–Raphson for diodes, BJTs, MOSFETs and op-amps. Node 0 is ground.

mod runtime;
pub use runtime::{breaker_rating, Runtime, Trace, DROPOUT, DROP_OUT, PICKUP, PULL_IN};

use crate::project::Method;
use nalgebra::{DMatrix, DVector};

const VT: f64 = 0.025852;
const GMIN: f64 = 1e-9;
/// Largest system solved. shortcut: the matrix is dense (memory m², time m³); use a sparse solver to go further.
const MAX_UNKNOWNS: usize = 3000;

#[derive(Clone, Copy, Debug)]
pub enum Wave {
    Dc(f64),
    Sine { amp: f64, freq: f64, phase: f64 },
    /// Square wave v1→v2 after `delay`, 50 % duty; `period` 0 means a single step.
    Pulse { v1: f64, v2: f64, delay: f64, period: f64 },
}

impl Wave {
    pub fn at(&self, t: f64) -> f64 {
        match *self {
            Wave::Dc(v) => v,
            Wave::Sine { amp, freq, phase } => amp * (std::f64::consts::TAU * freq * t + phase).sin(),
            Wave::Pulse { v1, v2, delay, period } => {
                if t < delay {
                    v1
                } else if period <= 0.0 || ((t - delay) % period) < period / 2.0 {
                    v2
                } else {
                    v1
                }
            }
        }
    }
}

#[derive(Clone, Debug)]
pub enum Elem {
    R { a: usize, b: usize, g: f64 },
    C { a: usize, b: usize, c: f64, v: f64, i: f64 },
    L { a: usize, b: usize, l: f64, v: f64, i: f64 },
    V { a: usize, b: usize, br: usize, w: Wave },
    /// Pushes current out of `a` into the circuit (returns through `b`).
    I { a: usize, b: usize, w: Wave },
    D { a: usize, k: usize, is: f64, n: f64 },
    Q { c: usize, b: usize, e: usize, is: f64, bf: f64, br: f64 },
    M { d: usize, g: usize, s: usize, k: f64, vth: f64 },
    Op { p: usize, n: usize, o: usize, br: usize, gain: f64, vsat: f64 },
    /// Ideal transformer: v(s1,s2) = n·v(p1,p2); branch = primary current into p1.
    X { p1: usize, p2: usize, s1: usize, s2: usize, br: usize, n: f64 },
}

fn ix(n: usize) -> Option<usize> {
    n.checked_sub(1)
}

/// exp() that grows linearly past e^40 so Newton steps stay finite.
fn lexp(x: f64) -> f64 {
    if x > 40.0 {
        40f64.exp() * (1.0 + x - 40.0)
    } else {
        x.exp()
    }
}

fn softplus(x: f64) -> f64 {
    if x > 30.0 {
        x
    } else {
        x.exp().ln_1p()
    }
}

impl Elem {
    /// Currents flowing from each terminal node into the device, for nonlinear devices.
    fn nonlinear(&self, v: &[f64]) -> Option<Vec<f64>> {
        match *self {
            Elem::D { is, n, .. } => {
                let vd = v[0] - v[1];
                let i = is * (lexp(vd / (n * VT)) - 1.0) + 1e-12 * vd;
                Some(vec![i, -i])
            }
            Elem::Q { is, bf, br, .. } => {
                let (vc, vb, ve) = (v[0], v[1], v[2]);
                let ef = lexp((vb - ve) / VT);
                let er = lexp((vb - vc) / VT);
                let ic = is * (ef - er) - is / br * (er - 1.0) + 1e-12 * (vc - ve);
                let ib = is / bf * (ef - 1.0) + is / br * (er - 1.0);
                Some(vec![ic, ib, -(ic + ib)])
            }
            Elem::M { k, vth, .. } => {
                let (mut vd, vg, mut vs) = (v[0], v[1], v[2]);
                let flip = vd < vs;
                if flip {
                    std::mem::swap(&mut vd, &mut vs);
                }
                let vov = 0.02 * softplus((vg - vs - vth) / 0.02);
                let vds = vd - vs;
                let mut id = if vds < vov { k * (vov * vds - vds * vds / 2.0) } else { k / 2.0 * vov * vov * (1.0 + 0.01 * (vds - vov)) };
                id += 1e-12 * vds;
                if flip {
                    id = -id;
                }
                Some(vec![id, 0.0, -id])
            }
            _ => None,
        }
    }

    fn terminals(&self) -> Vec<usize> {
        match *self {
            Elem::D { a, k, .. } => vec![a, k],
            Elem::Q { c, b, e, .. } => vec![c, b, e],
            Elem::M { d, g, s, .. } => vec![d, g, s],
            _ => vec![],
        }
    }

    fn is_nonlinear(&self) -> bool {
        matches!(self, Elem::D { .. } | Elem::Q { .. } | Elem::M { .. } | Elem::Op { .. })
    }
}

pub struct Sim {
    /// Node count including ground.
    pub n: usize,
    pub nb: usize,
    pub elems: Vec<Elem>,
    pub x: DVector<f64>,
    pub t: f64,
    pub h: f64,
    pub method: Method,
}

impl Sim {
    pub fn new(n: usize, nb: usize, elems: Vec<Elem>, h: f64, method: Method) -> Self {
        Self { n, nb, elems, x: DVector::zeros(n - 1 + nb), t: 0.0, h, method }
    }

    pub fn v(&self, node: usize) -> f64 {
        ix(node).map_or(0.0, |i| self.x[i])
    }

    fn vx(x: &DVector<f64>, node: usize) -> f64 {
        ix(node).map_or(0.0, |i| x[i])
    }

    /// Current through an element, from its first terminal to its second (into the device for nonlinear ones).
    pub fn current(&self, e: usize) -> f64 {
        match &self.elems[e] {
            Elem::R { a, b, g } => g * (self.v(*a) - self.v(*b)),
            Elem::C { i, .. } | Elem::L { i, .. } => *i,
            Elem::V { br, .. } | Elem::Op { br, .. } | Elem::X { br, .. } => self.x[self.n - 1 + br],
            Elem::I { w, .. } => -w.at(self.t),
            el => {
                let v: Vec<f64> = el.terminals().iter().map(|&nd| self.v(nd)).collect();
                el.nonlinear(&v).map_or(0.0, |f| f[0])
            }
        }
    }

    /// Companion-model conductance and history current for C and L in the current mode.
    fn companion(&self, e: &Elem, dc: bool) -> Option<(f64, f64)> {
        let h = self.h;
        let trap = self.method == Method::Trapezoidal;
        match *e {
            Elem::C { c, v, i, .. } => Some(if dc {
                (0.0, 0.0)
            } else if trap {
                let g = 2.0 * c / h;
                (g, -g * v - i)
            } else {
                let g = c / h;
                (g, -g * v)
            }),
            Elem::L { l, v, i, .. } => Some(if dc {
                (1e3, 0.0)
            } else if trap {
                let g = h / (2.0 * l);
                (g, i + g * v)
            } else {
                (h / l, i)
            }),
            _ => None,
        }
    }

    fn solve(&mut self, dc: bool) -> Result<(), String> {
        let nn = self.n - 1;
        let m = nn + self.nb;
        if m == 0 {
            return Ok(()); // nothing but ground
        }
        if m > MAX_UNKNOWNS {
            return Err(format!("This drawing is too large to simulate ({m} unknowns, the limit is {MAX_UNKNOWNS})"));
        }
        let nonlinear = self.elems.iter().any(Elem::is_nonlinear);
        let mut x = self.x.clone();
        let t = self.t;
        let g_st = |a: &mut DMatrix<f64>, p: usize, q: usize, g: f64| {
            if let Some(i) = ix(p) {
                a[(i, i)] += g;
            }
            if let Some(j) = ix(q) {
                a[(j, j)] += g;
            }
            if let (Some(i), Some(j)) = (ix(p), ix(q)) {
                a[(i, j)] -= g;
                a[(j, i)] -= g;
            }
        };
        // Current `i` leaving node p through the element into node q.
        let i_st = |z: &mut DVector<f64>, p: usize, q: usize, i: f64| {
            if let Some(k) = ix(p) {
                z[k] -= i;
            }
            if let Some(k) = ix(q) {
                z[k] += i;
            }
        };
        for _ in 0..100 {
            let mut a = DMatrix::<f64>::zeros(m, m);
            let mut z = DVector::<f64>::zeros(m);
            for e in &self.elems {
                match *e {
                    Elem::R { a: p, b: q, g } => g_st(&mut a, p, q, g),
                    Elem::C { a: p, b: q, .. } | Elem::L { a: p, b: q, .. } => {
                        let (g, i0) = self.companion(e, dc).unwrap();
                        g_st(&mut a, p, q, g);
                        i_st(&mut z, p, q, i0);
                    }
                    Elem::V { a: p, b: q, br, w } => {
                        let r = nn + br;
                        if let Some(i) = ix(p) {
                            a[(i, r)] += 1.0;
                            a[(r, i)] += 1.0;
                        }
                        if let Some(j) = ix(q) {
                            a[(j, r)] -= 1.0;
                            a[(r, j)] -= 1.0;
                        }
                        z[r] = w.at(t);
                    }
                    Elem::I { a: p, b: q, w } => i_st(&mut z, p, q, -w.at(t)),
                    Elem::X { p1, p2, s1, s2, br, n } => {
                        let r = nn + br;
                        // KCL: primary carries i, secondary carries -i/n; branch row: v(s1)-v(s2) - n·(v(p1)-v(p2)) = 0
                        for (node, kcl, row) in [(p1, 1.0, -n), (p2, -1.0, n), (s1, -1.0 / n, 1.0), (s2, 1.0 / n, -1.0)] {
                            if let Some(i) = ix(node) {
                                a[(i, r)] += kcl;
                                a[(r, i)] += row;
                            }
                        }
                    }
                    Elem::Op { p, n, o, br, gain, vsat } => {
                        let r = nn + br;
                        if let Some(i) = ix(o) {
                            a[(i, r)] += 1.0;
                            a[(r, i)] += 1.0;
                        }
                        let d0 = Self::vx(&x, p) - Self::vx(&x, n);
                        let th = (gain * d0 / vsat).tanh();
                        let fp = gain * (1.0 - th * th);
                        if let Some(i) = ix(p) {
                            a[(r, i)] -= fp;
                        }
                        if let Some(i) = ix(n) {
                            a[(r, i)] += fp;
                        }
                        z[r] = vsat * th - fp * d0;
                    }
                    ref el => {
                        let nodes = el.terminals();
                        let v0: Vec<f64> = nodes.iter().map(|&nd| Self::vx(&x, nd)).collect();
                        let f0 = el.nonlinear(&v0).unwrap();
                        let k = nodes.len();
                        let mut jac = vec![vec![0.0; k]; k];
                        for j in 0..k {
                            let mut vj = v0.clone();
                            vj[j] += 1e-6;
                            let fj = el.nonlinear(&vj).unwrap();
                            for i in 0..k {
                                jac[i][j] = (fj[i] - f0[i]) / 1e-6;
                            }
                        }
                        for i in 0..k {
                            let Some(r) = ix(nodes[i]) else { continue };
                            let mut rhs = -f0[i];
                            for j in 0..k {
                                rhs += jac[i][j] * v0[j];
                                if let Some(c) = ix(nodes[j]) {
                                    a[(r, c)] += jac[i][j];
                                }
                            }
                            z[r] += rhs;
                        }
                    }
                }
            }
            for i in 0..nn {
                a[(i, i)] += GMIN;
            }
            let sol = a.lu().solve(&z).ok_or_else(|| format!("Singular circuit matrix at t = {:.4} s", t))?;
            let delta = (&sol - &x).amax();
            x = sol;
            if !nonlinear || delta < 1e-6 + 1e-6 * x.amax() {
                break;
            }
        }
        if x.iter().any(|v| !v.is_finite()) {
            return Err(format!("Solver diverged at t = {:.4} s", t));
        }
        self.x = x;
        // Update reactive element history.
        for k in 0..self.elems.len() {
            let comp = self.companion(&self.elems[k], dc);
            let (va, vb) = match self.elems[k] {
                Elem::C { a, b, .. } | Elem::L { a, b, .. } => (self.v(a), self.v(b)),
                _ => continue,
            };
            let (g, i0) = comp.unwrap();
            if let Elem::C { v, i, .. } | Elem::L { v, i, .. } = &mut self.elems[k] {
                *v = va - vb;
                *i = g * *v + i0;
            }
        }
        Ok(())
    }

    pub fn step(&mut self) -> Result<(), String> {
        self.t += self.h;
        self.solve(false)
    }

    pub fn dc_op(&mut self) -> Result<(), String> {
        self.solve(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn divider_dc() {
        let e = vec![Elem::V { a: 1, b: 0, br: 0, w: Wave::Dc(10.0) }, Elem::R { a: 1, b: 2, g: 1e-3 }, Elem::R { a: 2, b: 0, g: 1e-3 }];
        let mut s = Sim::new(3, 1, e, 1e-4, Method::BackwardEuler);
        s.dc_op().unwrap();
        assert!((s.v(2) - 5.0).abs() < 1e-3);
    }

    #[test]
    fn rc_step_one_tau() {
        for m in [Method::BackwardEuler, Method::Trapezoidal] {
            let e = vec![Elem::V { a: 1, b: 0, br: 0, w: Wave::Dc(5.0) }, Elem::R { a: 1, b: 2, g: 1e-3 }, Elem::C { a: 2, b: 0, c: 1e-6, v: 0.0, i: 0.0 }];
            let mut s = Sim::new(3, 1, e, 1e-6, m);
            for _ in 0..1000 {
                s.step().unwrap();
            }
            let expect = 5.0 * (1.0 - (-1f64).exp());
            assert!((s.v(2) - expect).abs() < 0.02, "{m:?}: {}", s.v(2));
        }
    }

    #[test]
    fn diode_forward_drop() {
        let e = vec![Elem::V { a: 1, b: 0, br: 0, w: Wave::Dc(5.0) }, Elem::R { a: 1, b: 2, g: 1e-3 }, Elem::D { a: 2, k: 0, is: 1e-14, n: 1.0 }];
        let mut s = Sim::new(3, 1, e, 1e-4, Method::BackwardEuler);
        s.dc_op().unwrap();
        assert!(s.v(2) > 0.55 && s.v(2) < 0.75, "{}", s.v(2));
    }

    #[test]
    fn transformer_steps_down() {
        // 230 V primary, 230/24 ratio, 24 Ω load → 24 V and 1 A secondary, 0.104 A primary.
        let e = vec![Elem::V { a: 1, b: 0, br: 0, w: Wave::Dc(230.0) }, Elem::X { p1: 1, p2: 0, s1: 2, s2: 0, br: 1, n: 24.0 / 230.0 }, Elem::R { a: 2, b: 0, g: 1.0 / 24.0 }];
        let mut s = Sim::new(3, 2, e, 1e-4, Method::BackwardEuler);
        s.dc_op().unwrap();
        assert!((s.v(2) - 24.0).abs() < 0.01, "{}", s.v(2));
        assert!((s.current(1) - 24.0 / 230.0).abs() < 1e-3);
    }

    #[test]
    fn opamp_follower() {
        // out tied to -, + at 3 V
        let e = vec![Elem::V { a: 1, b: 0, br: 0, w: Wave::Dc(3.0) }, Elem::Op { p: 1, n: 2, o: 2, br: 1, gain: 1e5, vsat: 15.0 }, Elem::R { a: 2, b: 0, g: 1e-3 }];
        let mut s = Sim::new(3, 2, e, 1e-4, Method::BackwardEuler);
        s.dc_op().unwrap();
        assert!((s.v(2) - 3.0).abs() < 1e-2, "{}", s.v(2));
    }
}
