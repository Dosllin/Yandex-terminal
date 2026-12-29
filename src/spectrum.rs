//! ECHO 4 scenes use the player's PCM analyser. No line-in or capture client.
use super::*;

pub(super) fn draw(c: &mut Canvas, mode: usize, t: f32, a: &AnalysisFrame, quality: u8) {
    for p in &mut c.0 {
        *p = mul(*p, [0.28, 0.61, 0.30, 0.57][mode - 25]);
    }
    let count = [520, 920, 1500][quality.min(2) as usize];
    match mode {
        25 => grid(c, t, a),
        26 => fireflies(c, t, a, count),
        27 => scope(c, t, a),
        _ => sky(c, t, a, count),
    }
}
const ICE: Color = [0.06, 1.35, 2.4];
const WARM: Color = [2.6, 0.34, 0.09];
const PINK: Color = [2.3, 0.09, 1.1];
fn grid(c: &mut Canvas, t: f32, a: &AnalysisFrame) {
    const SIDES: usize = 16;
    let mut last = [(0., 0.); SIDES];
    let u = t * 2.7;
    // Project rings along a curved tunnel. Camera motion is continuous across the wrap.
    for layer in (0..35).rev() {
        let z = layer as f32 + 1.05 - u.fract();
        let k = z * 0.13 + t * 0.7;
        let r = (576. + 90. * a.bass) / z;
        let x = 400. + (k.sin() - (t * 0.7).sin()) * 91.;
        let y = 225. + ((k * 1.17).cos() - (t * 0.819).cos()) * 48.;
        let mut ring = [(0., 0.); SIDES];
        for (i, p) in ring.iter_mut().enumerate() {
            let theta = i as f32 * TAU / SIDES as f32 + t * 0.19 + z * 0.027;
            let (s, q) = theta.sin_cos();
            let scale = r * (1. + 0.08 * a.bands[i * 2]);
            *p = (x + scale * q, y + scale * s);
        }
        let h = (1. - z / 35.).clamp(0., 1.);
        for i in 0..SIDES {
            let beam = mix(ICE, PINK, (k + i as f32 * 0.38).cos() * 0.5 + 0.5);
            let col = mul(beam, h * (0.5 + 1.6 * a.bands[i * 2]));
            c.line(ring[i], ring[(i + 1) % SIDES], col);
            if layer != 34 {
                c.line(last[i], ring[i], mul(col, 0.55))
            }
            c.glow(ring[i], (r * 0.04).clamp(1.6, 7.), col);
        }
        last = ring
    }
}
fn fireflies(c: &mut Canvas, t: f32, a: &AnalysisFrame, n: usize) {
    let points = |t: f32, i: usize| {
        let p = rand(i * 3 + 9);
        let b = rand(i * 3 + 10);
        let phase = t * (0.54 + 0.29 * p) + b * TAU;
        let radius = 30. + p * 302. + (phase * 4. + p * 6.28).sin() * 33. + a.bass * 32.;
        let (s, q) = (phase + 0.8 * p).sin_cos();
        let tilt = (t * 0.24).sin();
        let (px, py) = spin(
            (
                s * radius,
                0.51 * q * radius + 47. * (p * 15. + t * 0.78).sin(),
            ),
            (tilt * 0.42).sin_cos(),
        );
        (400. + px, 225. + py)
    };
    for i in 1..n {
        let w = rand(i * 3 + 11);
        let p = points(t, i);
        let energy = a.bands[i % 32] * 1.8 + w * w;
        let color = mul(mix([0.24, 0.05, 1.5], WARM, w), 0.38 + energy);
        c.line(points(t - 0.017, i), p, color);
        c.glow(p, 1.45 + 3.1 * w * w + 2. * a.energy, color);
        if i % 7 == 0 {
            c.glow(p, 8. + 10. * energy, mul(color, 0.075))
        }
    }
}
fn scope(c: &mut Canvas, t: f32, a: &AnalysisFrame) {
    for x in (0..W).step_by(40) {
        c.line((x as f32, 0.), (x as f32, 449.), [0.015, 0.083, 0.081])
    }
    for y in (25..H).step_by(40) {
        c.line((0., y as f32), (799., y as f32), [0.015, 0.083, 0.081])
    }
    let mut up = (0., 225.);
    let mut down = up;
    for (i, &(l, r)) in a.wave.iter().enumerate() {
        let x = 12. + 775. * i as f32 / (a.wave.len() - 1) as f32;
        let hi = (x, 225. - r.clamp(-1., 1.) * 180.);
        let lo = (x, 225. - l.clamp(-1., 1.) * 180.);
        let beam = 1. - ((x / 800. - (t * 0.47).fract()).abs() * 9.).min(1.);
        let k = 0.76 + a.energy + beam;
        c.line(up, hi, mul([0.17, 2.1, 1.0], k));
        c.line(down, lo, mul(ICE, k));
        c.line(hi, lo, [0.055, 0.25, 0.23]);
        c.glow(hi, 5. + beam * 5., [0.04, 0.75, 0.4]);
        up = hi;
        down = lo;
    }
    for i in 0..32 {
        let x = 17. + i as f32 * 24.6;
        c.line((x, 423.), (x, 418. - 18. * a.bands[i]), [0.35, 1.1, 0.74])
    }
}
fn sky(c: &mut Canvas, t: f32, a: &AnalysisFrame, n: usize) {
    let (sn, cs) = (t * 0.11).sin_cos();
    let x0 = 400. + 70. * (t * 0.38).sin();
    let y0 = 225. + 32. * (t * 0.49).cos();
    for i in 1..n {
        let x = rand(7 * i + 11) * 2. - 1.;
        let y = rand(7 * i + 4) * 2. - 1.;
        let k = (rand(7 * i + 6) + t * 0.165).fract();
        let z = 1.025 - k;
        let (x, y) = spin((x * 163., y * 163.), (sn, cs));
        let p = (x0 + x / z, y0 + y / z);
        if !(-26.0..826.0).contains(&p.0) || !(-26.0..476.0).contains(&p.1) {
            continue;
        }
        let near = z + 0.013 + 0.043 * a.bass;
        let col = mul(
            mix([0.2, 0.39, 1.8], [2.5, 1.6, 0.72], rand(i * 11)),
            k * (1. + a.energy),
        );
        c.line((x0 + x / near, y0 + y / near), p, col);
        c.glow(p, 1.4 + 3.3 * k * k, col)
    }
}
pub(super) fn ambient(
    buf: &mut [u32],
    t: f32,
    colors: [Color; 3],
    a: &AnalysisFrame,
    dim: bool,
    quality: u8,
) {
    let step = [4usize, 2, 1][quality.min(2) as usize];
    let phase = t * 0.29;
    let centers: [Pt; 3] = std::array::from_fn(|i| {
        let f = phase + i as f32 * TAU / 3.;
        (0.50 + 0.47 * f.cos(), 0.47 + 0.42 * (1.16 * f).sin())
    });
    let gain = if dim { 0.20 } else { 0.82 };
    for j in (0..H).step_by(step) {
        let y = j as f32 / H as f32;
        for i in (0..W).step_by(step) {
            let x = i as f32 / W as f32;
            let mut rgb = [0.028, 0.026, 0.047];
            for (p, (cx, cy)) in centers.iter().enumerate() {
                let d = (x - cx).powi(2) + (y - cy).powi(2) * 0.63;
                add(
                    &mut rgb,
                    colors[p],
                    gain * (1. + a.energy * 0.27 + a.bands[p * 10] * 0.1) / (1. + d * 10.).powi(2),
                );
            }
            let edge = (1. - 0.66 * ((x - 0.5).powi(2) + (y - 0.5).powi(2))).max(0.35);
            let [r, g, b] = rgb.map(|k| (k * edge * 260.).min(255.) as u32);
            buf[j * W + i..j * W + (i + step).min(W)].fill((r << 16) | (g << 8) | b)
        }
        for y in j + 1..(j + step).min(H) {
            buf.copy_within(j * W..(j + 1) * W, y * W)
        }
    }
}
