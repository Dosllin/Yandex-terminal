use super::{AnalysisFrame, H, W};
#[derive(Default)]
pub(super) struct Retro {
    rev: Option<u64>,
    pub(super) angle: f32,
    pub(super) needle: f32,
    pub(super) active: bool,
    art: Vec<u32>,
    side: usize,
}

fn rgb(r: f32, g: f32, b: f32) -> u32 {
    let c = |v: f32| v.clamp(0., 255.) as u32;
    c(r) << 16 | c(g) << 8 | c(b)
}
fn scale(c: u32, k: f32) -> u32 {
    rgb(
        ((c >> 16) & 255) as f32 * k,
        ((c >> 8) & 255) as f32 * k,
        (c & 255) as f32 * k,
    )
}
fn tri(t: f32) -> f32 {
    1. - (t.rem_euclid(2.) - 1.).abs()
}
fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> bool {
    let u = (x.abs() - w + r).max(0.);
    let v = (y.abs() - h + r).max(0.);
    u * u + v * v <= r * r
}
impl Retro {
    pub(super) fn set(&mut self, a: &crate::app::App) {
        if self.rev == Some(a.cover.revision) {
            return;
        }
        self.rev = Some(a.cover.revision);
        self.side = a.cover.texture.size as usize;
        self.art = a
            .cover
            .texture
            .pixels
            .iter()
            .map(|&v| {
                let c = crate::core::art::linear_to_rgb(v);
                (c.r as u32) << 16 | (c.g as u32) << 8 | c.b as u32
            })
            .collect()
    }
    fn cover(&self, x: f32, y: f32) -> u32 {
        if self.side == 0 {
            return if x.abs() + y.abs() < 0.7 {
                0xffcd46
            } else {
                0x473052
            };
        }
        let at = |v: f32| {
            ((v * 0.5 + 0.5) * self.side as f32).clamp(0., (self.side - 1) as f32) as usize
        };
        self.art[at(y) * self.side + at(x)]
    }
    pub(super) fn render(
        &self,
        buf: &mut [u32],
        mode: usize,
        t: f32,
        a: &AnalysisFrame,
        quality: u8,
    ) {
        let step = if quality == 0 { 2 } else { 1 };
        let (sin, cos) = if mode == 19 {
            self.angle.sin_cos()
        } else {
            (t * 2.7).sin_cos()
        };
        let (s, c) = (0.56 + self.needle * 0.49).sin_cos();
        let kick = a.bass;
        for j in (0..H).step_by(step) {
            let y = j as f32 - 225.;
            for i in (0..W).step_by(step) {
                let x = i as f32 - 400.;
                let bin = a.bands[i * 32 / W];
                let bg = scale(
                    0x443446,
                    (1. - (x * x + y * y) / 209000.).max(0.1) * (0.65 + 0.45 * bin),
                );
                let color = match mode {
                    19 => {
                        let u = x + 50.;
                        let r = (u * u + y * y).sqrt();
                        // Fixed-length tonearm, rotating counterclockwise towards the centre.
                        let (ax, ay) = (x - 213., y + 142.);
                        let along = ay * c - ax * s;
                        let across = ax * c + ay * s;
                        let hub = ax.hypot(ay);
                        if hub < 23. {
                            if hub < 7. {
                                0x35312d
                            } else if hub < 17. {
                                0xd8c298
                            } else {
                                0x272324
                            }
                        } else if (178.0..211.).contains(&along) && across.abs() < 10. {
                            if along > 206. {
                                0xff9f29
                            } else {
                                scale(0xd0b890, 0.88 - across * 0.018)
                            }
                        } else if (-38.0..180.).contains(&along) && across.abs() < 4. {
                            scale(0xfff9f0, 0.94 - across.abs() * 0.13)
                        } else if (along + 38.).abs() < 11. && across.abs() < 12. {
                            0x4f5152
                        } else if r < 5. {
                            0xb7b9b8
                        } else if r < 65. {
                            self.cover((u * cos + y * sin) / 65., (y * cos - u * sin) / 65.)
                        } else if r < 189. {
                            let sheen = ((u * 0.45 + y * 0.89) / r).powi(10);
                            let groove = (r * 2.46 + (u * cos + y * sin) / r * 0.52).sin();
                            let l = 17. + 4.8 * groove + sheen * (44. + 18. * bin);
                            rgb(l, l + 1., l + 4.)
                        } else if r < 196. {
                            scale(
                                0xbdb7a1,
                                0.75 + 0.20 * ((u.atan2(y) + self.angle) * 115.).cos(),
                            )
                        } else if r < 201. {
                            0x100f10
                        } else if rounded(x, y, 301., 214., 19.) {
                            if (x - 233.).hypot(y - 158.) < 17. {
                                if self.active {
                                    scale(0x64ffad, 0.73 + kick * 0.25)
                                } else {
                                    0xf6a343
                                }
                            } else if (x - 246.).abs() < 17. && (y - 61.).abs() < 55. {
                                if (y - 16. - self.needle * 90.).abs() < 5. {
                                    0xeee2ca
                                } else {
                                    0x252327
                                }
                            } else {
                                scale(0x56372b, 0.92 + 0.05 * (y * 0.41 + x * 0.031).sin())
                            }
                        } else {
                            bg
                        }
                    }
                    20 => {
                        let u = x.abs() - 127.;
                        let v = y + 13.;
                        let r = (u * u + v * v).sqrt();
                        if !rounded(x, y, 294., 179., 19.) {
                            bg
                        } else if r < 13. {
                            0x13121a
                        } else if r < 40. {
                            let v = (v.atan2(u) * 6. + t * 13. * x.signum()).cos();
                            if v > 0.34 && r < 33. {
                                0x2d2930
                            } else {
                                0xede0c5
                            }
                        } else if r < 76. + 12. * (t * 0.2).sin() * x.signum() {
                            scale(0x553532, 0.83 + (r * 2.).cos() * 0.15)
                        } else if rounded(x, v, 224., 91., 39.) {
                            if x.abs() < 42. && v.abs() < 19. {
                                if ((x + 42.) % 12.) < 2. {
                                    0xdfdbce
                                } else {
                                    0x645952
                                }
                            } else {
                                0x171418
                            }
                        } else if y > 110. && x.abs() < 174. + 0.48 * (y - 110.) {
                            if y > 138.
                                && ((x.abs() - 120.).abs() < 11. || (x.abs() - 65.).abs() < 14.)
                            {
                                0x0c0b10
                            } else {
                                0x413b3f
                            }
                        } else if rounded(x, y + 21., 260., 129., 12.) {
                            if y < -116. {
                                if (x + 260.) / 520. < 0.4 + kick * 0.5 {
                                    0xff663b
                                } else {
                                    0xd7b865
                                }
                            } else if y > 85. {
                                0xe98425
                            } else {
                                0xede1ca
                            }
                        } else if (y.abs() - 154.).abs() < 6. && (x.abs() - 271.).abs() < 6. {
                            0xadaba6
                        } else {
                            0x292931
                        }
                    }
                    21 => {
                        let u = x / 342.;
                        let v = y / 192.;
                        let z = 1. + 0.06 * (u * u + v * v);
                        let trace = (y - 65. * a.wave[i * a.wave.len() / W].0).abs();
                        if !rounded(u * z, v * z, 1., 1., 0.12) {
                            0x151619
                        } else {
                            let k = (0.8 + 0.2 * (y * 2.).sin()) * (1. - 0.3 * (u * u + v * v));
                            let l = k * (0.26 + bin * 0.38 + 1.1 / (1. + trace * 0.17));
                            if x.abs() < 163. && y.abs() < 163. {
                                scale(self.cover(x * z / 163., y * z / 163.), l + 0.35)
                            } else {
                                scale(0x53ff94, l)
                            }
                        }
                    }
                    22 => {
                        let u = x - (tri(t * 0.19) * 2. - 1.) * 324.;
                        let v = y - (tri(t * 0.28) * 2. - 1.) * 149.;
                        if u.abs() < 72. && v.abs() < 72. {
                            self.cover(u / 72., v / 72.)
                        } else if u.abs() < 75. && v.abs() < 75. {
                            0xffdf56
                        } else {
                            scale(bg, 0.14 + 0.45 * bin)
                        }
                    }
                    23 => {
                        let col = (i / 12) as u32;
                        let seed = col.wrapping_mul(2654435761);
                        let row = (j / 16) as u32;
                        let code =
                            (seed.rotate_left(row % 32) ^ (t * 4.) as u32).wrapping_mul(663608941);
                        let bit = ((j % 16) / 2 * 5 + (i % 12) / 2) % 32;
                        let head = (t * (6. + (seed % 8) as f32) + ((seed >> 13) % 34) as f32
                            - row as f32)
                            .rem_euclid(34.);
                        if i % 12 >= 10 || j % 16 >= 14 || code >> bit & 1 == 0 {
                            0x010b0c
                        } else if head < 1. {
                            0xe0ffee
                        } else {
                            scale(0x23ff83, (1. - head / 25.).max(0.03) * (0.6 + bin * 0.7))
                        }
                    }
                    _ => {
                        let side = 113. + kick * 5.;
                        let v = y + 44.;
                        if x.abs() < side && v.abs() < side {
                            self.cover(x / side, v / side)
                        } else if (y - 93.).abs() < 2. + bin * 14. && x.abs() < 270. {
                            0xffdf72
                        } else {
                            scale(
                                self.cover(x / 440. + t.sin() * 0.04, y / 275.),
                                0.22 + 0.12 * bin,
                            )
                        }
                    }
                };
                buf[j * W + i..j * W + i + step].fill(color)
            }
            if step == 2 {
                buf.copy_within(j * W..(j + 1) * W, (j + 1) * W)
            }
        }
    }
}
