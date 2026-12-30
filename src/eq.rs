//! Bands and their response curves, using the same formulas as Equalizer APO.
use std::f64::consts::{LN_2, PI, SQRT_2};

/// Curves are drawn for the rate most Windows devices run at.
pub const RATE: f64 = 48000.;
pub const FREQ: (f64, f64) = (10., 22000.);
pub const GAIN: f64 = 30.;
pub const QUALITY: (f64, f64) = (0.05, 100.);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Peak,
    LowShelf,
    HighShelf,
    HighPass,
    LowPass,
    BandPass,
    Notch,
    AllPass,
}
impl Kind {
    pub const ALL: [Kind; 8] = [
        Kind::Peak,
        Kind::Notch,
        Kind::LowShelf,
        Kind::HighShelf,
        Kind::HighPass,
        Kind::LowPass,
        Kind::BandPass,
        Kind::AllPass,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Kind::Peak => "Peak",
            Kind::LowShelf => "Low shelf",
            Kind::HighShelf => "High shelf",
            Kind::HighPass => "High pass",
            Kind::LowPass => "Low pass",
            Kind::BandPass => "Band pass",
            Kind::Notch => "Notch",
            Kind::AllPass => "All pass",
        }
    }
    /// The keyword in an Equalizer APO file. `LSC` and `HSC` take a center
    /// frequency, unlike `LS` and `HS`.
    pub fn code(self) -> &'static str {
        match self {
            Kind::Peak => "PK",
            Kind::LowShelf => "LSC",
            Kind::HighShelf => "HSC",
            Kind::HighPass => "HPQ",
            Kind::LowPass => "LPQ",
            Kind::BandPass => "BP",
            Kind::Notch => "NO",
            Kind::AllPass => "AP",
        }
    }
    pub fn has_gain(self) -> bool {
        matches!(self, Kind::Peak | Kind::LowShelf | Kind::HighShelf)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band {
    pub on: bool,
    pub kind: Kind,
    pub freq: f64,
    pub gain: f64,
    pub q: f64,
}
fn round(v: f64, places: i32) -> f64 {
    let m = 10f64.powi(places);
    (v * m).round() / m
}
impl Band {
    /// Keeps values in range and at the precision that is written to disk.
    pub fn new(kind: Kind, freq: f64, gain: f64, q: f64) -> Self {
        let mut b = Self {
            on: true,
            kind,
            freq,
            gain,
            q,
        };
        b.settle();
        b
    }
    pub fn settle(&mut self) {
        let safe = |v: f64, or: f64| if v.is_finite() { v } else { or };
        self.freq = round(safe(self.freq, 1000.).clamp(FREQ.0, FREQ.1), 1);
        self.gain = round(safe(self.gain, 0.).clamp(-GAIN, GAIN), 2);
        self.q = round(safe(self.q, 1.).clamp(QUALITY.0, QUALITY.1), 3);
    }
    /// Whether removing the band would change the sound.
    pub fn works(&self) -> bool {
        self.on && (!self.kind.has_gain() || self.gain != 0.)
    }
    pub fn db(&self, freq: f64) -> f64 {
        if !self.works() {
            return 0.;
        }
        let a = 10f64.powf(self.gain / 40.);
        let (sn, cs) = (2. * PI * self.freq / RATE).sin_cos();
        let alpha = sn / (2. * self.q);
        let beta = 2. * a.sqrt() * alpha;
        let (p, m) = (a + 1., a - 1.);
        let (b, d) = match self.kind {
            Kind::LowPass => (
                [(1. - cs) / 2., 1. - cs, (1. - cs) / 2.],
                [1. + alpha, -2. * cs, 1. - alpha],
            ),
            Kind::HighPass => (
                [(1. + cs) / 2., -(1. + cs), (1. + cs) / 2.],
                [1. + alpha, -2. * cs, 1. - alpha],
            ),
            Kind::BandPass => ([alpha, 0., -alpha], [1. + alpha, -2. * cs, 1. - alpha]),
            Kind::Notch => ([1., -2. * cs, 1.], [1. + alpha, -2. * cs, 1. - alpha]),
            Kind::AllPass => return 0.,
            Kind::Peak => (
                [1. + alpha * a, -2. * cs, 1. - alpha * a],
                [1. + alpha / a, -2. * cs, 1. - alpha / a],
            ),
            Kind::LowShelf => (
                [
                    a * (p - m * cs + beta),
                    2. * a * (m - p * cs),
                    a * (p - m * cs - beta),
                ],
                [p + m * cs + beta, -2. * (m + p * cs), p + m * cs - beta],
            ),
            Kind::HighShelf => (
                [
                    a * (p + m * cs + beta),
                    -2. * a * (m + p * cs),
                    a * (p + m * cs - beta),
                ],
                [p - m * cs + beta, 2. * (m - p * cs), p - m * cs - beta],
            ),
        };
        let phi = (PI * freq / RATE).sin().powi(2);
        let power = |c: [f64; 3]| {
            let [x, y, z] = c;
            ((x + y + z).powi(2) - 4. * (x * y + 4. * x * z + y * z) * phi
                + 16. * x * z * phi * phi)
                .max(1e-12)
        };
        10. * (power(b) / power(d)).log10()
    }
}

/// Turns a shelf slope in dB per octave into the matching Q.
pub fn slope_q(gain: f64, slope: f64) -> f64 {
    let a = 10f64.powf(gain / 40.);
    let s = slope / 12.;
    1. / ((a + 1. / a) * (1. / s - 1.) + 2.).max(1e-6).sqrt()
}
/// Turns a bandwidth in octaves into the matching Q.
pub fn width_q(freq: f64, octaves: f64) -> f64 {
    let w = 2. * PI * freq / RATE;
    0.5 / (LN_2 / 2. * octaves * w / w.sin()).sinh()
}
/// The center frequency of a shelf that was given by its corner, as `LS` and `HS` are.
pub fn corner_center(low: bool, freq: f64, gain: f64, q: f64) -> f64 {
    let a = 10f64.powf(gain / 40.);
    let s = 1. / ((1. / (q * q) - 2.) / (a + 1. / a) + 1.);
    let factor = 10f64.powf(gain.abs() / 80. / s);
    if low {
        freq * factor
    } else {
        freq / factor
    }
}
/// The Q of each second-order section in a Butterworth or Linkwitz-Riley filter.
pub fn sections(order: usize, linkwitz: bool) -> Vec<f64> {
    let butter = |n: usize| {
        // Odd orders also have a real pole, which the caller adds.
        let first = if n.is_multiple_of(2) { 0.5 } else { 1. };
        (0..n / 2).map(move |k| 0.5 / (PI * (k as f64 + first) / n as f64).cos())
    };
    if !linkwitz {
        return butter(order).collect();
    }
    let half = order / 2;
    let mut all: Vec<f64> = butter(half).chain(butter(half)).collect();
    if half % 2 == 1 {
        all.push(0.5)
    }
    all
}

/// The bands and preamp for all channels, or the extra ones for left or right.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Side {
    pub preamp: f64,
    pub bands: Vec<Band>,
}
impl Side {
    pub fn flat() -> Self {
        let bands = [32., 64., 125., 250., 500., 1000., 2000., 4000., 8000., 16000.]
            .map(|f| Band::new(Kind::Peak, f, 0., SQRT_2))
            .into();
        Self { preamp: 0., bands }
    }
    pub fn is_empty(&self) -> bool {
        self.preamp == 0. && self.bands.is_empty()
    }
    pub fn db(&self, freq: f64) -> f64 {
        self.preamp + self.bands.iter().map(|b| b.db(freq)).sum::<f64>()
    }
}
/// The loudest point of the given sides played together.
pub fn peak(sides: &[&Side]) -> f64 {
    let sweep = (0..=480).map(|i| 20. * 1000f64.powf(i as f64 / 480.));
    let centers = sides.iter().flat_map(|s| s.bands.iter().map(|b| b.freq));
    sweep
        .chain(centers.filter(|f| (20. ..=20000.).contains(f)))
        .map(|f| sides.iter().map(|s| s.db(f)).sum())
        .fold(f64::MIN, f64::max)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[track_caller]
    fn near(a: f64, b: f64, by: f64) {
        assert!((a - b).abs() < by, "{a} is not close to {b}")
    }
    #[test]
    fn peaks_reach_their_gain_at_the_center() {
        for gain in [-12., -3., 4.6, 15.] {
            let b = Band::new(Kind::Peak, 1000., gain, 1.41);
            near(b.db(1000.), gain, 1e-6);
            near(b.db(20.), 0., 0.05);
        }
    }
    #[test]
    fn shelves_reach_half_their_gain_at_the_center() {
        for (kind, far, flat) in [(Kind::LowShelf, 20., 20000.), (Kind::HighShelf, 20000., 20.)] {
            let b = Band::new(kind, 1000., -6., 0.71);
            near(b.db(1000.), -3., 1e-6);
            near(b.db(far), -6., 0.05);
            near(b.db(flat), 0., 0.05);
        }
    }
    #[test]
    fn passes_and_notches_cut() {
        let hp = Band::new(Kind::HighPass, 80., 0., 0.7071);
        near(hp.db(80.), -3.01, 0.01);
        near(hp.db(20.), -24.1, 0.2);
        near(hp.db(5000.), 0., 0.01);
        near(Band::new(Kind::LowPass, 1000., 0., 0.7071).db(1000.), -3.01, 0.01);
        near(Band::new(Kind::BandPass, 1000., 0., 2.).db(1000.), 0., 1e-6);
        assert!(Band::new(Kind::Notch, 1000., 0., 5.).db(1000.) < -60.);
        assert_eq!(Band::new(Kind::AllPass, 1000., 0., 1.).db(1000.), 0.);
    }
    #[test]
    fn disabled_bands_do_nothing() {
        let mut b = Band::new(Kind::Peak, 1000., 9., 1.);
        b.on = false;
        assert_eq!(b.db(1000.), 0.);
    }
    #[test]
    fn converts_other_ways_to_give_the_width() {
        // A 12 dB slope is the steepest shelf without a bump: Q = 1/√2.
        near(slope_q(-6., 12.), 0.7071, 1e-3);
        near(width_q(1000., 1.), 1.41, 0.01);
        assert!(corner_center(true, 100., 6., 0.71) > 100.);
        assert!(corner_center(false, 5000., -6., 0.71) < 5000.);
    }
    #[test]
    fn cascades_meet_at_the_right_level() {
        let level = |order, lr| {
            sections(order, lr)
                .iter()
                .map(|q| Band { q: *q, ..Band::new(Kind::LowPass, 1000., 0., 1.) }.db(1000.))
                .sum::<f64>()
        };
        near(level(4, false), -3.01, 0.01);
        near(level(8, false), -3.01, 0.01);
        near(level(2, true), -6.02, 0.01);
        near(level(4, true), -6.02, 0.01);
        near(level(6, true), -6.02, 0.01);
    }
    #[test]
    fn peak_counts_every_side() {
        let mut all = Side::flat();
        all.preamp = -2.;
        all.bands[5].gain = 5.;
        near(peak(&[&all]), 3., 0.01);
        let left = Side { preamp: 1., bands: vec![] };
        near(peak(&[&all, &left]), 4., 0.01);
    }
}
