use super::PcmBlock;
pub const BANDS: [u32; 10] = [31, 63, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
#[derive(Clone, Copy, Default)]
struct Filter {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z: [[f32; 2]; 2],
}
impl Filter {
    fn peak(rate: u32, hz: u32, db: i8) -> Self {
        let a = 10f32.powf(db as f32 / 40.);
        let w = std::f32::consts::TAU * hz as f32 / rate as f32;
        let alpha = w.sin() / (2. * 1.41);
        let scale = 1. / (1. + alpha / a);
        let a1 = -2. * w.cos() * scale;
        Self {
            b0: (1. + alpha * a) * scale,
            b1: a1,
            b2: (1. - alpha * a) * scale,
            a1,
            a2: (1. - alpha / a) * scale,
            ..Default::default()
        }
    }
    fn sample(&mut self, c: usize, x: f32) -> f32 {
        let y = self.b0 * x + self.z[c][0];
        self.z[c][0] = self.b1 * x - self.a1 * y + self.z[c][1];
        self.z[c][1] = self.b2 * x - self.a2 * y;
        y
    }
}
#[derive(Default)]
pub struct Eq {
    pub normalize: bool,
    level: Level,
    rate: u32,
    settings: [i8; 10],
    filters: Vec<Filter>,
    headroom: f32,
}
impl Eq {
    pub fn configure(&mut self, rate: u32, settings: [i8; 10]) {
        self.rate = rate;
        self.settings = settings;
        self.filters = BANDS
            .into_iter()
            .zip(settings)
            .filter(|(hz, db)| *db != 0 && *hz < rate / 2)
            .map(|(hz, db)| Filter::peak(rate, hz, db.clamp(-12, 12)))
            .collect();
        self.headroom = 10f32.powf(-(*settings.iter().max().unwrap()).max(0) as f32 / 20.);
    }
    pub fn apply(&mut self, b: &mut PcmBlock, rate: u32, ch: u16) {
        if self.rate != rate || b.is_track_start {
            self.configure(rate, self.settings)
        }
        if self.normalize {
            let channels = ch.clamp(1, 2) as usize;
            self.level.process(
                &mut b.samples[..b.valid_frames * channels],
                rate,
                channels,
                b.is_track_start,
            )
        } else {
            self.level = Level::default()
        }
        if self.filters.is_empty() {
            return;
        }
        let ch = usize::from(ch.clamp(1, 2));
        for (i, x) in b.samples[..b.valid_frames * ch].iter_mut().enumerate() {
            let mut y = *x * self.headroom;
            for f in &mut self.filters {
                y = f.sample(i % ch, y)
            }
            *x = y.clamp(-1., 1.);
        }
    }
}
// Smooth, stereo-linked level matching. Do not amplify silence or tails.
#[derive(Default)]
struct Level {
    gain: f32,
    power: f32,
}
impl Level {
    fn process(&mut self, x: &mut [f32], rate: u32, ch: usize, reset: bool) {
        if x.is_empty() || rate == 0 {
            return;
        }
        if reset || self.gain == 0. {
            self.gain = 1.;
            self.power = 0.
        }
        let secs = x.len() as f32 / (rate as f32 * ch as f32);
        let mut sum = 0.;
        let mut peak = 0f32;
        for &v in x.iter() {
            sum += v * v;
            peak = peak.max(v.abs())
        }
        let power = sum / x.len() as f32;
        let old = self.gain;
        if power > 0.00010 {
            let width = if power > self.power { 0.22 } else { 2.8 };
            self.power = if self.power == 0. {
                power
            } else {
                self.power + (power - self.power) * (1. - (-secs / width).exp())
            };
            let target = (0.13 / self.power.sqrt()).clamp(0.25, 1.8);
            let speed = if target < old { 0.08 } else { 1.8 };
            self.gain += (target - old) * (1. - (-secs / speed).exp())
        }
        let limit = 0.98 / peak.max(0.01);
        let step = (self.gain - old) / (x.len() / ch) as f32;
        for (i, frame) in x.chunks_mut(ch).enumerate() {
            let gain = (old + step * (i + 1) as f32).min(limit);
            for v in frame {
                *v *= gain
            }
        }
    }
}
#[test]
fn normalization_is_optional_linked_and_bounded() {
    let mut eq = Eq::default();
    let mut block = PcmBlock {
        valid_frames: 256,
        ..Default::default()
    };
    block.samples.fill(0.7);
    eq.apply(&mut block, 48000, 2);
    assert_eq!(block.samples[0], 0.7);
    eq.normalize = true;
    for _ in 0..150 {
        block.samples.fill(0.7);
        eq.apply(&mut block, 48000, 2)
    }
    assert!(block.samples[0] < 0.3);
    assert_eq!(block.samples[0], block.samples[1]);
    block.samples.fill(0.);
    eq.apply(&mut block, 48000, 2);
    assert_eq!(block.samples[0], 0.);
    eq.normalize = false;
    block.samples.fill(0.7);
    eq.apply(&mut block, 48000, 2);
    assert_eq!(block.samples[0], 0.7)
}
pub fn blend(a: &mut PcmBlock, b: &PcmBlock, t: f32) {
    let t = t.clamp(0., 1.);
    let g = t * t * (3. - 2. * t);
    for (x, y) in a.samples.iter_mut().zip(&b.samples) {
        *x += (*y - *x) * g;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mix_endpoints_and_center() {
        for (t, want) in [(0., 1.), (0.5, 0.), (1., -1.)] {
            let mut a = PcmBlock::default();
            let mut b = PcmBlock::default();
            a.samples.fill(1.);
            b.samples.fill(-1.);
            blend(&mut a, &b, t);
            assert_eq!(a.samples[0], want);
        }
    }
    #[test]
    fn equalizer_attenuates_one_khz_without_channel_bleed() {
        let mut eq = Eq::default();
        let mut gains = [0; 10];
        gains[5] = -12;
        eq.configure(48000, gains);
        let mut b = PcmBlock {
            valid_frames: 256,
            ..Default::default()
        };
        for i in 0..256 {
            b.samples[2 * i] = (i as f32 * std::f32::consts::TAU / 48.).sin();
        }
        eq.apply(&mut b, 48000, 2);
        assert!(b.samples[384..].iter().all(|v| v.abs() < 0.31));
        assert!(b.samples.iter().skip(1).step_by(2).all(|v| *v == 0.));
    }
}
