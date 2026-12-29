// A small software light buffer shared by the Windows surface and offline tests.
// Colours accumulate in RGB before the glow pass and the 32-bit DIB conversion.
use crate::core::fft::AnalysisFrame;
use std::f32::consts::TAU;
pub const WIDTH: usize = 800;
pub const HEIGHT: usize = 450;
const W: usize = WIDTH;
const H: usize = HEIGHT;
const BW: usize = W / 4;
const BH: usize = H.div_ceil(4);
#[path = "retro.rs"]
mod retro;
#[path = "spectrum.rs"]
mod spectrum;
const NAMES: [&str; 31] = [
    "Изумруд",
    "Гипертоннель",
    "Неоновый закат",
    "Полярное сияние",
    "Калейдоскоп",
    "Звёздный дождь",
    "Спектр 2000",
    "Шёлк",
    "Жидкая плазма",
    "Acid Tunnel",
    "Fractal Dream",
    "Liquid Metal",
    "Black Hole",
    "Cosmic Dust",
    "Electric Storm",
    "Infinity Mirror",
    "Neural Network",
    "CRT Dreams",
    "Psychedelic",
    "Винил",
    "Кассета",
    "CRT · осциллограф",
    "DVD · обложка",
    "Matrix",
    "Синема",
    "3D · Неоновый туннель",
    "Частицы · Орбиты",
    "Осциллограф · Фосфор",
    "Звёздное поле",
    "Ambient · Цвета обложки",
    "Караоке · Текст",
];
type Color = [f32; 3];
type Pt = (f32, f32);
fn mix(a: Color, b: Color, f: f32) -> Color {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * f)
}
fn mul(a: Color, k: f32) -> Color {
    a.map(|x| x * k)
}
fn add(a: &mut Color, b: Color, k: f32) {
    for i in 0..3 {
        a[i] += b[i] * k;
    }
}
fn rand(i: usize) -> f32 {
    let mut x = (i as u32).wrapping_mul(0x9E3779B9);
    x = (x ^ (x >> 16)).wrapping_mul(0x85ebca6b);
    (x ^ (x >> 13)) as f32 / u32::MAX as f32
}
fn spin((x, y): Pt, (s, c): Pt) -> Pt {
    (x * c - y * s, x * s + y * c)
}
fn polar(a: f32, r: f32) -> Pt {
    let (s, c) = a.sin_cos();
    (400. + c * r, 225. + s * r)
}
fn band(a: &AnalysisFrame, f: f32) -> f32 {
    let k = f.clamp(0., 1.) * 31.;
    let i = k as usize;
    a.bands[i] + (a.bands[(i + 1).min(31)] - a.bands[i]) * k.fract()
}
struct Canvas(Vec<Color>);
impl Canvas {
    #[inline]
    fn dot(&mut self, (x, y): Pt, col: Color) {
        if !(x >= 0. && y >= 0. && x < 799. && y < 449.) {
            return;
        }
        let i = y as usize * W + x as usize;
        let (fx, fy) = (x.fract(), y.fract());
        add(&mut self.0[i], col, (1. - fx) * (1. - fy));
        add(&mut self.0[i + 1], col, fx * (1. - fy));
        add(&mut self.0[i + W], col, (1. - fx) * fy);
        add(&mut self.0[i + W + 1], col, fx * fy);
    }
    fn line(&mut self, p: Pt, q: Pt, col: Color) {
        let (dx, dy) = (q.0 - p.0, q.1 - p.1);
        let count = dx.abs().max(dy.abs()).ceil().clamp(1., 1600.) as usize;
        let step = 1. / count as f32;
        for i in 0..count {
            let f = i as f32 * step;
            self.dot((p.0 + f * dx, p.1 + f * dy), col);
        }
    }
    fn glow(&mut self, (x, y): Pt, r: f32, col: Color) {
        let s = 1. / (r * r);
        for j in (y - r).max(0.) as usize..((y + r) as usize + 1).min(H) {
            let h = 1. - (j as f32 - y).powi(2) * s;
            for i in (x - r).max(0.) as usize..((x + r) as usize + 1).min(W) {
                let f = (h - (i as f32 - x).powi(2) * s).max(0.);
                add(&mut self.0[j * W + i], col, f * f * f);
            }
        }
    }
    fn dust(&mut self, t: f32, color: Color, n: usize) {
        for i in 1..=n {
            let k = rand(i + 27);
            let xy = (
                (rand(i) * 800. + t * (2. + k * 8.)).rem_euclid(800.),
                450. * rand(i + 1351),
            );
            self.dot(
                xy,
                mul(color, k * k * (0.75 + 0.25 * (t * 2. + i as f32).sin())),
            );
        }
    }
}

pub struct Show {
    retro: retro::Retro,
    pub pixels: Vec<u32>,
    pub auto: bool,
    pub quality: u8,
    pub elapsed: f32,
    palette: [Color; 3],
    target: [Color; 3],
    spinning: bool,
    needle: f32,
    phase: f32,
    rpm: f32,
    trails: Vec<u32>,
    mode: usize,
    time: f32,
    age: f32,
    light: Canvas,
    blur: Vec<Color>,
    scratch: Vec<Color>,
    history: [[f32; 32]; 64],
}
impl Show {
    pub fn new() -> Self {
        Self {
            pixels: vec![0; W * H],
            retro: Default::default(),
            auto: false,
            quality: 0,
            elapsed: 0.,
            palette: [[1., 0.46, 0.07], [0.12, 0.3, 1.], [0.6, 0.12, 0.5]],
            target: [[1., 0.46, 0.07], [0.12, 0.3, 1.], [0.6, 0.12, 0.5]],
            spinning: false,
            needle: 0.,
            phase: 0.,
            rpm: 0.,
            trails: Vec::new(),
            mode: 0,
            time: 0.,
            age: 0.,
            light: Canvas(vec![[0.; 3]; W * H]),
            blur: vec![[0.; 3]; BW * BH],
            scratch: vec![[0.; 3]; BW * BH],
            history: [[0.; 32]; 64],
        }
    }
    pub fn artwork(&mut self, a: &crate::app::App) {
        self.spinning = a.snapshot.state == crate::core::types::TransportState::Playing;
        self.needle = a
            .snapshot
            .duration_ms
            .filter(|d| *d > 0)
            .map(|d| (a.snapshot.position_ms as f32 / d as f32).clamp(0., 1.))
            .unwrap_or(0.);
        let (p, q) = a.cover.accent_rgb();
        self.target = [[p.r, p.g, p.b], [q.r, q.g, q.b], a.fusion.tint]
            .map(|rgb| rgb.map(|c| 0.06 + c as f32 / 255.));
        if (19..=24).contains(&self.mode) {
            self.retro.set(a)
        }
    }
    pub fn lyrics_screen(&self) -> bool {
        self.mode == 30
    }
    pub fn cinema(&self) -> bool {
        self.mode == 24
    }
    pub fn name(&self) -> &str {
        NAMES[self.mode]
    }
    pub fn step(&mut self, delta: i32) {
        self.choose((self.mode as i32 + delta).rem_euclid(NAMES.len() as i32) as usize);
    }
    pub fn choose(&mut self, mode: usize) {
        self.mode = mode % NAMES.len();
        self.age = 0.;
        self.light.0.fill([0.; 3]);
        self.pixels.fill(0);
    }
    // CPU feedback, sampled at the chosen resolution. One lookup per channel per tile.
    fn feedback(&mut self, a: &AnalysisFrame) {
        let step = [4usize, 2, 1][self.quality as usize];
        let t = self.time;
        let bass = a.bass;
        let energy = a.energy;
        let (sn, cs) = (0.012 + 0.035 * bass).sin_cos();
        let zoom = 0.985 - 0.045 * energy;
        self.trails.resize(W * H, 0);
        std::mem::swap(&mut self.trails, &mut self.pixels);
        let mode = self.mode - 9;
        let shift = mode as f32 * 0.57 + t * 0.38;
        let palette: [[_; 3]; 256] = std::array::from_fn(|i| {
            let p = i as f32 * TAU / 256. + shift;
            [p, p + 2.10, p + 4.19].map(|u| 12. + 243. * (0.5 + 0.5 * u.cos()).powi(2))
        });
        let (s, c) = (t * 0.38).sin_cos();
        let pulse = 0.5 + 0.55 * energy + 0.27 * bass;
        for j in (0..H).step_by(step) {
            let y = (j as f32 - H as f32 * 0.5) / 225.;
            for i in (0..W).step_by(step) {
                let x = (i as f32 - W as f32 * 0.5) / 225.;
                let r = (x * x + y * y).sqrt() + 0.004;
                let b = y.atan2(x);
                let f = a.bands[((b.abs() * 10.) as usize).min(31)];
                let ridge = |v: f32| 1. / (1. + v * v);
                let (p, v) = match mode {
                    0 => {
                        let z = 4. / (r + 0.07) + t * 3. + bass;
                        (
                            z + 2. * b,
                            (ridge(5. * z.sin()) + ridge(7. * (b * 6. + 0.7 * z).cos()))
                                * (r * 3.).min(1.),
                        )
                    }
                    1 => {
                        let (mut u, mut v) = (x, y);
                        let mut glow = 0.;
                        for _ in 0..5 {
                            let k = 1.28 / (u * u + v * v).max(0.18);
                            u = u.abs() * k - 0.85 - 0.19 * s;
                            v = v.abs() * k - 0.64 - 0.17 * c;
                            glow += ridge(10. * v)
                        }
                        (u + t, glow * 0.7)
                    }
                    2 => {
                        let u = (x * 5. + t + (y * 6. - t).sin()).cos()
                            + (y * 5. + s * 4. + bass).sin();
                        (
                            u * 2. + t,
                            0.18 + 0.95 * ridge(4. * (u * 4. + r * 3.).cos()),
                        )
                    }
                    3 => {
                        let h = (x * x + 10. * y * y).sqrt();
                        let d = 0.37 + 0.09 * bass;
                        (
                            1.3 + r * 5. + 0.3 * t,
                            if r < d {
                                0.
                            } else {
                                1.8 * ridge(52. * (r - d))
                                    + ridge(4. * (h - 0.78))
                                        * (0.6 + 0.4 * (8. * b + 7. / r + t * 5.).sin())
                            },
                        )
                    }
                    4 => {
                        let z = r.ln() * 8. - t * 6.;
                        let ray = (b * 47. + z * 0.13).sin();
                        (
                            z * 0.45 + b,
                            0.13 + 1.6
                                * ridge(8. * ray)
                                * ridge(3. * (z + (b * 31.).sin() * 7.).sin()),
                        )
                    }
                    5 => {
                        let jag =
                            (x * 24. + t * 9.).sin() * 0.06 + (x * 61. - t * 21.).sin() * 0.024;
                        let u = y + jag + 0.27 * (x * 4. + t).sin() + 0.2 * f;
                        (
                            x * 2. + 5. * u,
                            1.8 * ridge(u * 63.)
                                + 0.55 * ridge((u + 0.21 * (x * 8. - t).sin()) * 26.),
                        )
                    }
                    6 => {
                        let u = (x * c + y * s).abs();
                        let v = (x * s - y * c).abs();
                        let z = (u.max(v) + 0.04).ln() * 9. - t * 4.;
                        (z + u, 0.16 + ridge(6. * z.sin()) + ridge(24. * (u - v)))
                    }
                    7 => {
                        let u = x * 5. + 0.44 * (y * 8. + t).sin();
                        let v = y * 5. + 0.41 * (x * 6. - t).sin();
                        let k = u.sin().abs() + v.sin().abs();
                        (
                            u - v,
                            1.4 * ridge(5. * k)
                                + 0.62 * ridge(11. * (u + v).sin())
                                + 0.32 * ridge(9. * v.sin()),
                        )
                    }
                    8 => {
                        let u = x * (1. + 0.17 * r * r);
                        let v = y * (1. + 0.17 * r * r);
                        let z = v + 0.29 * (u * 5. + t * 4.).sin() + 0.15 * f;
                        (
                            u + t + v * 1.6,
                            (0.28 + 1.55 * ridge(18. * z))
                                * (0.7 + 0.3 * (v * 160.).sin())
                                * ridge(r * r * 0.48),
                        )
                    }
                    _ => {
                        let z = (6. * b + t + 3. * r).sin() + 0.6 * (r * 12. - t * 4.).cos();
                        (z * 3. + r * 7., 0.17 + ridge(4. * (4. * z + bass).cos()))
                    }
                };
                let color = palette[((p * 40.) as i32 & 255) as usize];
                let sx = (400. + 225. * zoom * (x * cs - y * sn)).clamp(0., 799.) as usize;
                let sy = (225. + 225. * zoom * (y * cs + x * sn)).clamp(0., 449.) as usize;
                let old = self.trails[sy * W + sx];
                let mut rgb = 0;
                for (k, col) in color.into_iter().enumerate() {
                    let bits = 16 - 8 * k;
                    let prev = ((old >> bits) & 255) as f32;
                    let val = (pulse + f * 0.35) * v * col;
                    rgb |= ((val * 0.73 + prev * 0.58).min(255.) as u32) << bits;
                }
                self.pixels[j * W + i..j * W + i + step].fill(rgb)
            }
            for n in 1..step.min(H - j) {
                self.pixels.copy_within(j * W..(j + 1) * W, (j + n) * W)
            }
        }
    }
    pub fn render(&mut self, a: &AnalysisFrame, dt: f32) {
        self.age += dt;
        if self.auto && self.age >= 20. {
            self.step(1);
        }
        self.time = (self.time + dt * (0.68 + 0.72 * a.bass + a.energy)).rem_euclid(8192.);
        let t = self.time;
        self.history.rotate_right(1);
        self.history[0] = a.bands;
        let blend = 1. - (-dt * 1.35).exp();
        for (c, to) in self.palette.iter_mut().zip(self.target) {
            *c = mix(*c, to, blend)
        }
        self.rpm +=
            ((if self.spinning { 100.0 / 3.0 } else { 0. }) - self.rpm) * (1. - (-dt * 5.).exp());
        self.phase = (self.phase + dt * TAU * self.rpm / 60.).rem_euclid(TAU);
        if self.mode >= 29 {
            spectrum::ambient(
                &mut self.pixels,
                t,
                self.palette,
                a,
                self.mode == 30,
                self.quality,
            );
            return;
        }
        if self.mode >= 25 {
            spectrum::draw(&mut self.light, self.mode, t, a, self.quality);
            self.finish();
            return;
        }
        if self.mode >= 19 {
            self.retro.angle = self.phase;
            self.retro.needle = self.needle;
            self.retro.active = self.spinning;
            self.retro
                .render(&mut self.pixels, self.mode, self.time, a, self.quality);
            return;
        }
        if self.mode >= 9 {
            self.feedback(a);
            return;
        }
        let decay = [0.46, 0.40, 0., 0.26, 0.5, 0.63, 0.1, 0.59, 0.][self.mode];
        for p in &mut self.light.0 {
            *p = mul(*p, decay);
        }
        let c = &mut self.light;
        match self.mode {
            0 => emerald(c, t, a),
            1 => tunnel(c, t, a),
            2 => sunset(c, t, a, &self.history),
            3 => aurora(c, t, a),
            4 => mandala(c, t, a),
            5 => warp(c, t, a),
            6 => equalizer(c, t, a, &self.history),
            7 => silk(c, t, a),
            _ => plasma(c, t, a),
        }
        self.finish();
    }
    fn finish(&mut self) {
        self.blur.fill([0.; 3]);
        for (i, p) in self.light.0.iter().enumerate() {
            add(&mut self.blur[(i / W / 4) * BW + (i % W) / 4], *p, 0.0625);
        }
        // Two separable box passes and bilinear upsampling give the lines a soft halo.
        for radius in [1, 3] {
            for y in 0..BH {
                for x in 0..BW {
                    let mut s = [0.; 3];
                    for j in x.saturating_sub(radius)..=(x + radius).min(BW - 1) {
                        add(&mut s, self.blur[y * BW + j], 1.);
                    }
                    self.scratch[y * BW + x] = mul(s, 1. / (radius * 2 + 1) as f32);
                }
            }
            for y in 0..BH {
                for x in 0..BW {
                    let mut s = [0.; 3];
                    for j in y.saturating_sub(radius)..=(y + radius).min(BH - 1) {
                        add(&mut s, self.scratch[j * BW + x], 1.);
                    }
                    self.blur[y * BW + x] = mul(s, 1. / (radius * 2 + 1) as f32);
                }
            }
        }
        let channel = |v: f32| (v * 283. / (1. + v)).min(255.) as u32;
        for y in 0..H {
            for x in 0..W {
                let i = y * W + x;
                let col = x / 4;
                let row = y / 4;
                let sample = |r: usize| {
                    mix(
                        self.blur[r * BW + col],
                        self.blur[r * BW + (col + 1).min(BW - 1)],
                        (x % 4) as f32 * 0.25,
                    )
                };
                let halo = mix(
                    sample(row),
                    sample((row + 1).min(BH - 1)),
                    (y % 4) as f32 * 0.25,
                );
                let mut rgb = self.light.0[i];
                add(&mut rgb, halo, 1.35);
                self.pixels[i] = (channel(rgb[0]) << 16) | (channel(rgb[1]) << 8) | channel(rgb[2]);
            }
        }
    }
}

fn emerald(c: &mut Canvas, t: f32, a: &AnalysisFrame) {
    c.dust(t, [0.4, 1., 0.75], 1600);
    c.glow((400., 225.), 338., [0.003, 0.039, 0.025]);
    let size = 126. + 36. * a.bass;
    let rot = (0.48 * t).sin_cos();
    for j in 0..52 {
        let v = j as f32 / 52.;
        let mut last = None;
        let tilt = (v * TAU + t * 0.29).sin_cos();
        let col = mix(
            [0.055, 0.65, 0.32],
            [0.68, 0.95, 0.03],
            (0.5 + v * 6. + t * 0.4).sin() * 0.5 + 0.5,
        );
        for i in 0..=360 {
            let u = i as f32 / 360.;
            let phi = u * TAU;
            let r = size
                * (0.87
                    + 0.16 * (phi * 3. + t * 1.3 + v * TAU).cos()
                    + 0.21 * band(a, (2. * u - 1.).abs()));
            let (s, k) = phi.sin_cos();
            let (y, z) = spin((s * r, 26. * (phi * 4. + t + v * TAU).sin()), tilt);
            let (x, y) = spin((k * r, y), rot);
            let d = 440. / (460. - z);
            let p = (400. + x * d, 225. + y * d);
            if let Some(q) = last {
                c.line(q, p, mul(col, 0.59 * d * d));
            }
            last = Some(p);
        }
    }
    for i in 1..850 {
        let r = size * (1.12 + rand(i) * 1.6);
        let p = polar(TAU * rand(i + 300) + t * 150. / r, r);
        c.dot(p, mul([0.63, 1.5, 0.4], 1.1 - rand(i)));
    }
}

fn tunnel(c: &mut Canvas, t: f32, a: &AnalysisFrame) {
    let flight = t * 5.;
    for layer in 0..43 {
        let d = (layer as f32 + 1. - flight.fract()) / 42.;
        let r = 520. * (-3.88 * d).exp();
        let cx = 400. + 124. * d * (t * 0.82 - d * 3.).sin();
        let cy = 225. + 80. * d * (t * 0.74 - d * 4.).cos();
        let mut last = None;
        let col = mix(
            [0.06, 0.46, 1.7],
            [1.6, 0.04, 0.48],
            0.5 + 0.5 * (layer as f32 * 0.24 - flight.floor() * 0.24).sin(),
        );
        for i in 0..=144 {
            let u = i as f32 / 144.;
            let angle = u * TAU;
            let radius = r
                * (0.91
                    + 0.13 * (angle * 6. + d * 12. + t).sin()
                    + 0.27 * band(a, (2. * u - 1.).abs()));
            let (s, k) = (angle + t * 0.37 + d * 2.7).sin_cos();
            let p = (cx + radius * k, cy + radius * s);
            if let Some(q) = last {
                c.line(q, p, mul(col, 1.5 * (1. - d).max(0.) * (0.65 + a.energy)));
            }
            last = Some(p);
            if i % 6 == 0 {
                c.line(
                    p,
                    (cx + radius * k * 0.91, cy + radius * s * 0.91),
                    mul(col, 0.31 * (1. - d).max(0.)),
                );
            }
        }
    }
}

fn sunset(c: &mut Canvas, t: f32, a: &AnalysisFrame, history: &[[f32; 32]; 64]) {
    c.glow((400., 180.), 400., [0.15, 0.009, 0.12]);
    c.dust(t, [0.79, 0.61, 1.1], 900);
    let r = 92. + a.bass * 15.;
    for y in 35..245 {
        let q = (y as f32 - 149.) / r;
        if q.abs() >= 1. || (q > -0.1 && y % 14 < ((q + 0.1) * 8.) as usize) {
            continue;
        }
        let w = (r * (1. - q * q).sqrt()) as usize;
        let col = mix([5., 1.24, 0.037], [2.2, 0.009, 0.34], (q + 1.) * 0.5);
        c.0[y * W + 400 - w..y * W + 400 + w].fill(col);
    }
    for j in 0..52 {
        let f = j as f32 / 51.;
        let mut last = None;
        for i in 0..=128 {
            let u = i as f32 / 128.;
            let x = (u - 0.5) * (900. + f * 1280.);
            let slope = (x.abs() / 330.).min(1.).powf(1.4);
            let b = history[51 - j][((u * 31.) as usize).min(31)];
            let y = 235. + f * f * 222.
                - slope
                    * (30.
                        + b * 110.
                        + 19. * (u * 38. + f * 10. + t).sin()
                        + 28. * (u * 29. - t * 0.63 + f * 7.).cos());
            let p = (400. + x, y);
            let col = mix([1.3, 0.018, 0.49], [0.018, 0.68, 1.7], f);
            if let Some(q) = last {
                c.line(q, p, mul(col, 0.35 + f));
            }
            if i % 4 == 0 {
                c.dot(p, mul(col, 2.));
            }
            last = Some(p);
        }
    }
    for i in -12..=12 {
        let x = i as f32 * 17.;
        c.line((400. + x, 236.), (400. + x * 3.1, 450.), [0.02, 0.16, 0.46]);
    }
}

fn aurora(c: &mut Canvas, t: f32, a: &AnalysisFrame) {
    c.dust(t, [0.98, 1., 1.4], 1700);
    c.glow((390., 271.), 390., [0.008, 0.014, 0.066]);
    for layer in 0..3 {
        let j = layer as f32;
        for i in 0..W {
            let u = i as f32 / 800.;
            let x = i as f32;
            let f = band(a, u);
            let y = 143.
                + j * 48.
                + 46. * (u * 7. + t * 0.84 + j).sin()
                + 26. * (u * 15. - t * 1.14 + j * 3.).cos()
                + f * 34.;
            let h = 58. + f * 116. + 25. * (x * 0.10 + t * 3.).sin();
            let col = mix(
                [0.04, 0.96, 0.53],
                [0.44, 0.05, 1.2],
                0.5 + 0.5 * (t * 0.52 + u * 5. + j * 1.8).cos(),
            );
            let k = (0.38 + 0.48 * rand(i / 2 + layer * 927) + 0.2 * (x * 0.29 + t).sin()) * 0.42;
            for dy in 0..h as usize {
                let b = dy as f32 / h;
                let top = y - dy as f32;
                if top < 0. {
                    break;
                }
                let pos = top as usize * W + i;
                add(&mut c.0[pos], col, k * (1. - b).powi(3));
                let reflected = 692. - top + 3. * (dy as f32 * 2. + t * 3.).sin();
                if reflected < 450. {
                    add(
                        &mut c.0[reflected as usize * W + i],
                        col,
                        k * 0.33 * (1. - b),
                    );
                }
            }
            c.dot((x, y), mul(col, k * 2.7));
        }
    }
    for i in 0..W {
        let x = i as f32;
        let y = 340. - (x * 0.019).sin() * 14. - (x * 0.048).sin() * 6. - rand(i) * 5.;
        for j in y as usize..358 {
            c.0[j * W + i] = [0.002, 0.003, 0.009];
        }
    }
}

fn mandala(c: &mut Canvas, t: f32, a: &AnalysisFrame) {
    for j in 0..17 {
        let u = j as f32 / 17.;
        let mut last = None;
        let col = mix(
            [1.54, 0.23, 0.015],
            [0.42, 0.03, 1.4],
            0.5 + 0.5 * (7. * u + t * 0.5).sin(),
        );
        for i in 0..=896 {
            let angle = i as f32 * TAU / 896.;
            let r = 32.
                + u * 187.
                + (22. + 44. * a.bass) * (angle * 7. + t + u * 7.).sin()
                + 31. * (14. * angle - u * 6. + t * 0.37).cos()
                + 33. * band(a, (angle * 3.5).sin().abs());
            let p = polar(angle + t * 0.22 + u * 0.36, r.abs());
            if let Some(q) = last {
                c.line(q, p, mul(col, 0.49 + 0.48 * a.energy));
            }
            last = Some(p);
            if i % 64 == 0 {
                c.glow(p, 3.8, [0.9, 0.61, 0.07]);
            }
        }
    }
    c.glow((400., 225.), 69. + a.bass * 14., [0.35, 0.055, 0.003]);
}

fn warp(c: &mut Canvas, t: f32, a: &AnalysisFrame) {
    let cx = 400. + 107. * (t * 0.65).sin();
    let cy = 225. + 66. * (t * 0.94).cos();
    c.glow((cx, cy), 229., [0.012, 0.025, 0.088]);
    for i in 1..2200 {
        let phase = (rand(i + 4485) + t * (0.107 + 0.139 * rand(i + 2210))).fract();
        let k = rand(i);
        let r = 6. + phase.powi(3) * 490.;
        let (s, q) = (k * TAU + t * 0.043).sin_cos();
        let col = mix(
            [0.025, 0.57, 1.55],
            [1.68, 0.22, 0.025],
            rand(i * 53).powi(3),
        );
        let p = (cx + q * r, cy + s * r);
        let b = band(a, k);
        let len = r * (0.014 + 0.15 * b + 0.045 * a.bass);
        c.line(
            (p.0 - q * len, p.1 - s * len),
            p,
            mul(col, (0.11 + 0.77 * b) * phase),
        );
        if phase > 0.43 {
            c.glow(p, 1.3 + phase * 1.7, mul(col, phase * 1.7));
        }
    }
}

fn equalizer(c: &mut Canvas, t: f32, a: &AnalysisFrame, history: &[[f32; 32]; 64]) {
    c.glow((400., 254.), 340., [0.007, 0.014, 0.023]);
    let shear = 100. * (t * 0.48).sin();
    for row in (0..32).rev() {
        let d = row as f32 / 32.;
        for i in 0..32 {
            let x = 400. + (i as f32 - 15.5) * (21. - d * 6.) + d * shear;
            let y = 383. - d * 212.;
            let mag = history[row * 2][i];
            let h = 5. + mag * 168. * (1. - d * 0.4);
            let w = (8. - d * 3.) as usize;
            if row != 0 {
                let col = mix([0.14, 0.032, 0.64], [0.01, 0.54, 0.75], 1. - d);
                c.line(
                    (x - w as f32, y - h),
                    (x + w as f32, y - h),
                    mul(col, 0.45 + mag),
                );
                c.line((x, y - h), (x, y), mul(col, 0.066));
            } else {
                for j in 0..h as usize / 6 + 1 {
                    let tint = if j < 14 {
                        mix([0.02, 0.52, 0.7], [0.19, 1.18, 0.06], j as f32 / 14.)
                    } else {
                        mix(
                            [1.3, 1.05, 0.02],
                            [1.65, 0.018, 0.02],
                            ((j - 14) as f32 / 10.).min(1.),
                        )
                    };
                    let yp = y as usize - j * 6;
                    for k in 0..5 {
                        for dx in x as usize - w..x as usize + w {
                            c.0[(yp - k) * W + dx] = if k == 4 { [0.; 3] } else { tint };
                            if yp > 330 {
                                c.0[(2 * 389 - yp + k) * W + dx] =
                                    mul(tint, 0.21 * (yp - 330) as f32 / 53.);
                            }
                        }
                    }
                }
                let py = y - a.peaks[i] * 168. - 14.;
                c.line((x - 8., py), (x + 8., py), [2., 1.3, 0.52]);
            }
        }
    }
}

fn silk(c: &mut Canvas, t: f32, a: &AnalysisFrame) {
    for i in 0..62 {
        let f = i as f32 / 62.;
        let col = mix([0.005, 0.34, 0.81], [0.96, 0.018, 0.42], f);
        let mut last = None;
        for j in 0..=520 {
            let u = j as f32 / 520.;
            let wave = a.wave[(u * 127.) as usize];
            let z = TAU * (u * 1.87 + f * 0.42) + t;
            let amp = 62. + 104. * band(a, u) + a.bass * 37.;
            let y = 225.
                + amp * z.sin() * (u * TAU * 0.5).sin()
                + 59. * (u * 8. - f * 6. + t * 0.64).cos()
                + (wave.0 + wave.1) * 34. * (1. - f).powi(8);
            let p = (u * 800., y);
            if let Some(q) = last {
                c.line(q, p, mul(col, if i % 14 == 0 { 1.35 } else { 0.14 }));
            }
            last = Some(p);
        }
    }
}

fn plasma(c: &mut Canvas, t: f32, a: &AnalysisFrame) {
    let mut lut = [[0.; 3]; 512];
    for (i, col) in lut.iter_mut().enumerate() {
        let u = i as f32 * TAU / 512.;
        *col = [
            (0.51 + 0.49 * u.cos()).powi(5) * 0.8,
            (0.5 + 0.5 * (u - 2.1).cos()).powi(6) * 0.32,
            (0.5 + 0.5 * (u + 1.6).cos()).powi(3) * 0.65,
        ];
    }
    let centers: [Pt; 6] = std::array::from_fn(|i| {
        let p = i as f32;
        (
            400. + 290. * (t * 0.77 + p * 3.4).sin(),
            225. + 157. * (t * (0.58 + 0.04 * p) + p * 1.14).cos(),
        )
    });
    let mut field = vec![0.; (BW + 1) * (BH + 1)];
    for j in 0..=BH {
        for i in 0..=BW {
            let (x, y) = (i as f32 * 4., j as f32 * 4.);
            let mut z = 0.32 * (x * 0.016 + t).sin() + 0.29 * (y * 0.024 - t * 1.25).cos();
            for (k, &(cx, cy)) in centers.iter().enumerate() {
                z += (10400. + 9100. * a.bands[k * 5])
                    / (6200. + (x - cx).powi(2) + (y - cy).powi(2));
            }
            field[j * (BW + 1) + i] = z * 208. + t * 62.;
        }
    }
    for y in 0..H {
        for x in 0..W {
            let (fx, fy) = ((x % 4) as f32 * 0.25, (y % 4) as f32 * 0.25);
            let index = y / 4 * (BW + 1) + x / 4;
            let at = |i: usize| field[i] + fx * (field[i + 1] - field[i]);
            let value = at(index) * (1. - fy) + at(index + BW + 1) * fy;
            let k = value as i32 & 511;
            let line = (1. - (k - 233).abs() as f32 / 13.).max(0.).powi(3);
            let mut col = lut[k as usize];
            add(&mut col, [0.6, 1., 1.], line * (0.41 + a.energy));
            c.0[y * W + x] = col;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vinyl_stops_and_ambient_eases_toward_new_artwork() {
        let mut show = Show::new();
        show.choose(19);
        show.spinning = true;
        let a = AnalysisFrame::default();
        show.render(&a, 1.);
        assert!((33.0..33.34).contains(&show.rpm));
        show.spinning = false;
        show.render(&a, 2.);
        assert!(show.rpm < 0.01);
        show.choose(29);
        let before = show.palette;
        show.target = [[0.4, 0.8, 0.6]; 3];
        show.render(&a, 0.1);
        assert!(show.palette[0][0] < before[0][0] && show.palette[0][0] > show.target[0][0]);
        show.choose(30);
        assert!(show.lyrics_screen());
    }
    #[test]
    fn scenes_are_distinct_and_reactive() {
        let mut show = Show::new();
        let mut audio = AnalysisFrame::default();
        audio.bass = 0.78;
        audio.energy = 0.53;
        audio.bands.fill(0.67);
        audio.peaks.fill(0.85);
        let mut signatures = std::collections::HashSet::new();
        for m in 0..NAMES.len() {
            show.choose(m);
            show.time = 3.;
            show.render(&AnalysisFrame::default(), 0.);
            let idle = show.pixels.clone();
            show.choose(m);
            show.render(&audio, 0.);
            assert_ne!(idle == show.pixels, true, "{}", show.name());
            assert!(show.pixels.iter().filter(|p| **p > 0x101010).count() > 1500);
            if let Some(dir) = std::env::var_os("ECHO_TEST_SCENES")
                && [19, 25, 26, 27, 28, 29].contains(&m)
            {
                let mut demo = Show::new();
                demo.choose(m);
                demo.quality = 2;
                demo.spinning = true;
                demo.time = 3.;
                let mut frame = AnalysisFrame::default();
                frame.bass = 0.64;
                frame.energy = 0.5;
                for (i, p) in frame.bands.iter_mut().enumerate() {
                    *p = 0.4 + 0.27 * (i as f32 * 0.9).sin()
                }
                for (i, p) in frame.wave.iter_mut().enumerate() {
                    *p = (
                        (i as f32 * 0.090).sin() * 0.61,
                        (i as f32 * 0.13).cos() * 0.42,
                    )
                }
                for _ in 0..4 {
                    demo.render(&frame, 1. / 30.);
                }
                let output = image::RgbImage::from_fn(W as u32, H as u32, |x, y| {
                    let pixel = demo.pixels[y as usize * W + x as usize];
                    image::Rgb([(pixel >> 16) as u8, (pixel >> 8) as u8, pixel as u8])
                });
                image::imageops::resize(&output, 400, 225, image::imageops::FilterType::Triangle)
                    .save(std::path::PathBuf::from(dir).join(format!("scene{m}.png")))
                    .unwrap();
            }
            let sig = show.pixels.iter().map(|p| *p as u64).sum::<u64>();
            assert!(signatures.insert(sig));
        }
        show.auto = true;
        show.age = 19.99;
        show.render(&audio, 0.04);
        assert_eq!(show.mode, 0);
        show.step(-1);
        assert_eq!(show.mode, NAMES.len() - 1);
    }
}
