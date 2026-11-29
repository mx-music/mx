//! How a render's attack compares with a recording's, through windows short enough to see it: the long windows partials are followed through blur the strike, and a partial lost by the fit hides in the noise beside it.

use super::db;
use super::partials::{self, CLEAR, Note, Spectra};
use rustfft::{FftPlanner, num_complex::Complex};

/// The stretches after each sound's strike the attack is compared over, in seconds.
pub const STRETCHES: [(f64, f64); 3] = [(0.0, 0.02), (0.02, 0.06), (0.06, 0.15)];

/// The bands a third of an octave wide from 100 Hz the attack is compared in.
const LOWEST: f64 = 100.0;

/// The bands compared are those within this many dB of the recording's loudest in the stretch.
const WITHIN: f64 = 50.0;

/// The recording's peaks counted are those within this many dB of its loudest as the note starts.
const STRONG: f64 = 30.0;

/// The frames after the first, 20 and 40 ms on, a peak must still stand in to be a line rather than the strike's noise.
const LASTING: [usize; 2] = [8, 16];

/// A render's peak further than this below the recording's leaves the recording's peak lost.
const SHORT: f64 = 10.0;

/// The mean gap in dB over the third-octave bands in each of the `STRETCHES` after each sound's strike, each stretch through one Hann window, the render brought to the recording's total over the first 150 ms.
pub fn gaps(
    recording: &[f64],
    rate: f64,
    rendered: &[f64],
    render_rate: f64,
    top: f64,
) -> Vec<f64> {
    let top = top.min(0.45 * rate.min(render_rate));
    let bands: Vec<(f64, f64)> = (0..)
        .map(|k| LOWEST * 2f64.powf(k as f64 / 3.0))
        .map(|low| (low, low * 2f64.powf(1.0 / 3.0)))
        .take_while(|(_, high)| *high <= top)
        .collect();
    let theirs = |from, to| {
        band_powers(
            recording,
            rate,
            partials::strike(recording),
            from,
            to,
            &bands,
        )
    };
    let ours = |from, to| {
        band_powers(
            rendered,
            render_rate,
            partials::strike(rendered),
            from,
            to,
            &bands,
        )
    };
    let total = |powers: Vec<f64>| powers.iter().sum::<f64>().max(1e-30);
    let gain = total(theirs(0.0, 0.15)) / total(ours(0.0, 0.15));
    STRETCHES
        .iter()
        .map(|&(from, to)| {
            let (a, b) = (theirs(from, to), ours(from, to));
            let loudest = a.iter().cloned().fold(0.0, f64::max);
            let gaps: Vec<f64> = a
                .iter()
                .zip(&b)
                .filter(|(a, _)| 10.0 * (**a / loudest).log10() > -WITHIN)
                .map(|(a, b)| (10.0 * (b * gain / a).max(1e-30).log10()).abs())
                .collect();
            gaps.iter().sum::<f64>() / gaps.len().max(1) as f64
        })
        .collect()
}

// The power in each band of the samples from `from` to `to` seconds after `struck`, through a Hann window over them.
fn band_powers(
    sound: &[f64],
    rate: f64,
    struck: usize,
    from: f64,
    to: f64,
    bands: &[(f64, f64)],
) -> Vec<f64> {
    let length = ((to - from) * rate).round() as usize;
    let start = struck + (from * rate).round() as usize;
    let size = (2 * length).next_power_of_two();
    let mut buffer: Vec<Complex<f64>> = (0..size)
        .map(|i| {
            let sample = if i < length {
                sound.get(start + i).copied().unwrap_or(0.0)
            } else {
                0.0
            };
            let hann = 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / length as f64).cos();
            Complex::new(if i < length { sample * hann } else { 0.0 }, 0.0)
        })
        .collect();
    FftPlanner::<f64>::new()
        .plan_fft_forward(size)
        .process(&mut buffer);
    let bin = rate / size as f64;
    bands
        .iter()
        .map(|(low, high)| {
            let (a, b) = (
                (low / bin).ceil() as usize,
                ((high / bin).ceil() as usize).min(size / 2),
            );
            buffer[a.min(b)..b].iter().map(|c| c.norm_sqr()).sum()
        })
        .collect()
}

/// The recording's peaks within 30 dB of its loudest as the note starts, standing clear of its floor and still standing 40 ms on, and how many of them the render lacks: it has no peak within the recording's resolution of the peak, moved by the render's pitch `ratio`, or its peak there is more than 10 dB below, brought up by `shift`.
pub fn lost(theirs: &Note, ours: &Spectra, ratio: f64, shift: f64) -> (usize, usize) {
    let spectra = &theirs.spectra;
    let start = spectra.settled().start;
    let (Some(frame), Some(mine)) = (
        spectra.frames.get(start),
        ours.frames.get(ours.settled().start),
    ) else {
        return (0, 0);
    };
    let loudest = frame.iter().cloned().fold(0.0, f64::max);
    let lowest = (0.5 * theirs.f0).max(LOWEST);
    let last = frame.len().saturating_sub(3);
    let mut peaks: Vec<(f64, f64)> = (2..last)
        .filter(|&i| {
            let freq = i as f64 * spectra.bin;
            frame[i] > frame[i - 1]
                && frame[i] >= frame[i + 1]
                && frame[i] > frame[i - 2]
                && frame[i] >= frame[i + 2]
                && freq > lowest
                && db(frame[i]) > db(loudest) - STRONG
                && db(frame[i]) > theirs.floor.at(freq) + CLEAR
                && LASTING.iter().all(|later| {
                    spectra.frames.get(start + later).is_some_and(|f| {
                        let best =
                            (i - 1..=i + 1).fold(i - 1, |b, j| if f[j] > f[b] { j } else { b });
                        f[best] >= f[best - 1]
                            && f[best] >= f[best + 1]
                            && db(f[best]) > theirs.floor.at(freq) + CLEAR
                    })
                })
        })
        .map(|i| partials::peak_near(frame, spectra.bin, i as f64 * spectra.bin, spectra.bin))
        .collect();
    peaks.sort_by(|a, b| b.1.total_cmp(&a.1));
    // A line the measure leaves out as not the instrument's, such as another string ringing along, is not the render's to sound.
    let mut kept: Vec<(f64, f64)> = theirs.left_out.iter().map(|t| (t.freq, 0.0)).collect();
    let others = kept.len();
    for peak in peaks {
        if kept
            .iter()
            .all(|k| (k.0 - peak.0).abs() > 2.0 * spectra.resolution)
        {
            kept.push(peak);
        }
    }
    let kept = &kept[others..];
    let missing = kept
        .iter()
        .filter(|(freq, level)| {
            let freq = freq * ratio;
            let low = ((freq - spectra.resolution) / ours.bin).floor().max(1.0) as usize;
            let high =
                (((freq + spectra.resolution) / ours.bin).ceil() as usize).min(mine.len() - 2);
            let best = (low..=high.max(low))
                .fold(low, |best, i| if mine[i] > mine[best] { i } else { best });
            let standing = mine[best] >= mine[best - 1] && mine[best] >= mine[best + 1];
            !standing || db(mine[best]) + shift < level - SHORT
        })
        .count();
    (missing, kept.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    const RATE: f64 = 48000.0;

    // A G#6 string with its overtones at `overtones`, each a third of the fundamental at the strike and falling faster, and white noise at `hiss` over its first 40 ms.
    fn string(overtones: &[f64], hiss: f64) -> Vec<f64> {
        let mut seed = 7u64;
        (0..(RATE * 1.0) as usize)
            .map(|i| {
                let t = i as f64 / RATE;
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                let white = (seed >> 11) as f64 / (1u64 << 53) as f64 - 0.5;
                let overtones = overtones
                    .iter()
                    .map(|f| 0.3 * (2.0 * PI * f * t).sin() * (-t / 0.1).exp())
                    .sum::<f64>();
                0.3 * ((2.0 * PI * 1661.2 * t).sin() * (-t / 0.5).exp() + overtones)
                    + if t < 0.04 { hiss * white } else { 0.0 }
            })
            .collect()
    }

    #[test]
    fn a_render_with_the_recording_s_hiss_at_the_strike_misses_its_attack_by_less_than_one_without()
    {
        let recording = string(&[5038.0], 0.02);
        let same = gaps(&recording, RATE, &string(&[5038.0], 0.02), RATE, 16000.0);
        let dry = gaps(&recording, RATE, &string(&[5038.0], 0.0), RATE, 16000.0);
        assert!(same[0] < 0.5, "the same sound {} dB off", same[0]);
        assert!(
            dry[0] > same[0] + 3.0,
            "without its hiss {} dB off, with it {}",
            dry[0],
            same[0]
        );
    }

    #[test]
    fn an_overtone_the_render_sounds_30_hz_sharp_is_lost() {
        let recording = string(&[5038.0], 0.0);
        let theirs = partials::measure(&recording, RATE, 92.0, 0.9, false, 8000.0);
        let lost_with = |overtone: f64| {
            let rendered = string(&[overtone], 0.0);
            lost(
                &theirs,
                &partials::spectra(&rendered, RATE, 1661.2, 0.9),
                1.0,
                0.0,
            )
        };
        let (missing, count) = lost_with(5038.0);
        assert_eq!((missing, count), (0, 2));
        assert_eq!(lost_with(5068.0), (1, 2));
    }
}
