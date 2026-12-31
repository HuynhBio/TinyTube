//! Microphone capture (`cpal`), stereo-to-mono + 16 kHz anti-aliased resampler, and word formatting.
#[cfg(feature = "voice-search")]
use anyhow::{Context, Result, anyhow};
#[cfg(feature = "voice-search")]
use std::sync::Arc;
#[cfg(feature = "voice-search")]
use std::sync::atomic::{AtomicU32, Ordering};

pub const TARGET_SAMPLE_RATE: u32 = 16_000;
/// 40 ms frame at 16 kHz, matching `tinyasr`'s internal `FR = 640` frame granularity.
pub const FRAME_SAMPLES_16K: usize = 640;

#[derive(Clone, Debug, PartialEq)]
pub struct WordPiece {
    pub text: String,
    pub join: bool,
}

#[cfg(feature = "voice-search")]
impl From<&tinyasr::Word> for WordPiece {
    fn from(w: &tinyasr::Word) -> Self {
        Self { text: w.text.clone(), join: w.join }
    }
}

pub struct Resampler16k {
    in_rate: u32,
    channels: usize,
    ratio: f64,
    pos: f64,
    prev: f32,
    prev2: f32,
    has_prev: bool,
    frontend: AudioFrontend,
}

/// Lightweight speech front-end at 16 kHz:
/// 1) 1st-order 80 Hz high-pass filter to remove 50/60 Hz mains hum and fan/desk rumble.
/// 2) Soft Auto-Gain Control (AGC) with noise gate + smooth tanh limiter so distant/quiet
///    speech hits the INT4 model's optimal dynamic range without boosting background silence.
pub struct AudioFrontend {
    hp_alpha: f32,
    hp_prev_in: f32,
    hp_prev_out: f32,
    env: f32,
    gain: f32,
}

impl AudioFrontend {
    pub fn new(sample_rate: u32) -> Self {
        let sr = sample_rate.max(1) as f32;
        let rc = 1.0 / (2.0 * std::f32::consts::PI * 80.0);
        let dt = 1.0 / sr;
        let hp_alpha = rc / (rc + dt);
        Self {
            hp_alpha,
            hp_prev_in: 0.0,
            hp_prev_out: 0.0,
            env: 0.0,
            gain: 1.0,
        }
    }

    #[inline]
    pub fn process_sample(&mut self, x: f32) -> f32 {
        // 1. 80 Hz high-pass filter
        let hp = self.hp_alpha * (self.hp_prev_out + x - self.hp_prev_in);
        self.hp_prev_in = x;
        self.hp_prev_out = hp;

        // 2. Smooth amplitude envelope (fast attack, gentle release)
        let abs = hp.abs();
        let coeff = if abs > self.env { 0.015 } else { 0.0008 };
        self.env += coeff * (abs - self.env);

        // 3. Noise-gated soft AGC: only boost when speech-like energy is present (> 0.008)
        let target_gain = if self.env > 0.008 {
            (0.22 / self.env).clamp(1.0, 4.0)
        } else {
            1.0
        };
        let g_coeff = if target_gain < self.gain { 0.02 } else { 0.0015 };
        self.gain += g_coeff * (target_gain - self.gain);

        // 4. Soft limiter above 0.85 to preserve waveform shape without hard digital clipping
        let y = hp * self.gain;
        if y.abs() > 0.85 {
            y.signum() * (0.85 + 0.15 * ((y.abs() - 0.85) / 0.15).tanh())
        } else {
            y
        }
    }
}

impl Resampler16k {
    pub fn new(in_rate: u32, channels: u16) -> Self {
        let rate = in_rate.max(1);
        Self {
            in_rate: rate,
            channels: usize::from(channels.max(1)),
            ratio: rate as f64 / TARGET_SAMPLE_RATE as f64,
            pos: 0.0,
            prev: 0.0,
            prev2: 0.0,
            has_prev: false,
            frontend: AudioFrontend::new(TARGET_SAMPLE_RATE),
        }
    }

    /// Downmixes interleaved `channels` samples to mono, applies light anti-aliasing + linear
    /// resampling to 16 kHz and the 80 Hz high-pass / Soft AGC speech front-end, appends to `out`,
    /// and returns the raw input RMS level in `0.0..=1.0`.
    pub fn process_f32(&mut self, interleaved: &[f32], out: &mut Vec<f32>) -> f32 {
        let ch = self.channels;
        let frames = interleaved.len() / ch;
        if frames == 0 {
            return 0.0;
        }
        let inv_ch = 1.0 / ch as f32;
        let ratio = self.ratio;
        let passthrough = self.in_rate == TARGET_SAMPLE_RATE;
        let downsample = self.in_rate > TARGET_SAMPLE_RATE;
        let mut sum_sq = 0.0_f64;

        for frame in interleaved.chunks_exact(ch) {
            let mut mono = 0.0_f32;
            for &s in frame {
                if s.is_finite() {
                    mono += s;
                }
            }
            mono = (mono * inv_ch).clamp(-1.0, 1.0);
            sum_sq += (mono as f64) * (mono as f64);

            if passthrough {
                out.push(self.frontend.process_sample(mono));
                continue;
            }

            // 3-tap binomial low-pass [0.25, 0.5, 0.25] before downsampling reduces aliasing
            // while preserving crisp 3–7 kHz speech consonants better than a wide boxcar average.
            let cur = if !self.has_prev {
                self.has_prev = true;
                self.prev2 = mono;
                self.prev = mono;
                mono
            } else {
                let filtered = if downsample {
                    0.25 * self.prev2 + 0.5 * self.prev + 0.25 * mono
                } else {
                    mono
                };
                self.prev2 = self.prev;
                filtered
            };

            while self.pos < 1.0 {
                let frac = self.pos as f32;
                let sample = self.prev + (cur - self.prev) * frac;
                out.push(self.frontend.process_sample(sample));
                self.pos += ratio;
            }
            self.pos -= 1.0;
            self.prev = cur;
        }

        ((sum_sq / frames as f64).sqrt() as f32).clamp(0.0, 1.0)
    }
}

#[inline]
pub fn i16_to_f32(s: i16) -> f32 {
    (s as f32 / 32_768.0).clamp(-1.0, 1.0)
}

#[inline]
pub fn u16_to_f32(s: u16) -> f32 {
    ((s as f32 - 32_768.0) / 32_768.0).clamp(-1.0, 1.0)
}

fn format_iter<'a>(
    words: impl Iterator<Item = (&'a str, bool)>,
    clean_trailing_period: bool,
) -> String {
    let mut buf = String::new();
    for (raw, join) in words {
        let t = raw.trim();
        if t.is_empty() {
            continue;
        }
        if !buf.is_empty() && !join {
            buf.push(' ');
        }
        buf.push_str(t);
    }
    let trimmed = buf.trim();
    let cleaned = if clean_trailing_period
        && !trimmed.contains("://")
        && !trimmed.contains("youtube.com")
        && !trimmed.contains("youtu.be")
    {
        trimmed.trim_end_matches(['.', '。']).trim()
    } else {
        trimmed
    };
    if !cleaned.chars().any(char::is_alphanumeric) {
        return String::new();
    }
    cleaned.to_string()
}

/// Formats committed + open + tail ASR words into a clean search-bar query string.
pub fn format_word_pieces(
    committed: &[WordPiece],
    open: &[WordPiece],
    tail: &[WordPiece],
    clean_trailing_period: bool,
) -> String {
    let iter = committed
        .iter()
        .chain(open.iter())
        .chain(tail.iter())
        .map(|w| (w.text.as_str(), w.join));
    format_iter(iter, clean_trailing_period)
}

#[cfg(feature = "voice-search")]
pub fn start_mic_capture(
    tx: std::sync::mpsc::SyncSender<Vec<f32>>,
    level_bits: Arc<AtomicU32>,
) -> Result<cpal::Stream> {
    use cpal::SampleFormat;
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

    let host = cpal::default_host();
    let device = host
        .default_input_device()
        .ok_or_else(|| anyhow!("{}", crate::i18n::t("No microphone found. Check your audio input device.")))?;

    // Prefer the OS native default input configuration (e.g. 48 kHz WASAPI shared mode / PipeWire)
    // for lowest latency and highest driver stability; `Resampler16k` handles anti-aliased conversion.
    let supported = device
        .default_input_config()
        .with_context(|| crate::i18n::t("Could not open microphone configuration."))?;

    let sample_format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    let in_rate = config.sample_rate.0;
    let channels = config.channels;
    let err_fn = |err| eprintln!("voice_search: microphone stream error: {err}");

    let mut resampler = Resampler16k::new(in_rate, channels);
    let mut staged = Vec::with_capacity(FRAME_SAMPLES_16K * 2);

    let mut push_f32 = move |samples: &[f32]| {
        let rms = resampler.process_f32(samples, &mut staged);
        level_bits.store(rms.to_bits(), Ordering::Relaxed);
        if staged.len() >= FRAME_SAMPLES_16K {
            // Swap the whole staged buffer out with zero memmove; `tinyasr::Session::push`
            // internally buffers arbitrary lengths into exact 40 ms frames.
            let chunk = std::mem::replace(&mut staged, Vec::with_capacity(FRAME_SAMPLES_16K * 2));
            let _ = tx.try_send(chunk);
        }
    };

    let stream = match sample_format {
        SampleFormat::F32 => device.build_input_stream(
            &config,
            move |data: &[f32], _| push_f32(data),
            err_fn,
            None,
        ),
        SampleFormat::I16 => {
            let mut conv = Vec::new();
            device.build_input_stream(
                &config,
                move |data: &[i16], _| {
                    conv.clear();
                    conv.extend(data.iter().copied().map(i16_to_f32));
                    push_f32(&conv);
                },
                err_fn,
                None,
            )
        }
        SampleFormat::U16 => {
            let mut conv = Vec::new();
            device.build_input_stream(
                &config,
                move |data: &[u16], _| {
                    conv.clear();
                    conv.extend(data.iter().copied().map(u16_to_f32));
                    push_f32(&conv);
                },
                err_fn,
                None,
            )
        }
        other => {
            return Err(anyhow!("unsupported microphone sample format: {other:?}"));
        }
    }
    .with_context(|| crate::i18n::t("Could not access microphone."))?;

    stream
        .play()
        .with_context(|| crate::i18n::t("Could not start microphone stream."))?;
    Ok(stream)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wp(text: &str, join: bool) -> WordPiece {
        WordPiece { text: text.to_string(), join }
    }

    #[test]
    fn resampler_converts_48k_stereo_and_44k1_mono_to_16k_without_clipping_or_nan() {
        // 1. 48 kHz stereo -> 16 kHz mono (exact 3:1 ratio)
        let mut rs_48 = Resampler16k::new(48_000, 2);
        let mut stereo = Vec::with_capacity(48_000 * 2);
        for i in 0..48_000 {
            let v = (2.0 * std::f32::consts::PI * 440.0 * (i as f32 / 48_000.0)).sin() * 0.8;
            stereo.push(v);
            stereo.push(v);
        }
        let mut out_48 = Vec::new();
        let mut last_rms = 0.0_f32;
        for chunk in stereo.chunks(960) {
            last_rms = rs_48.process_f32(chunk, &mut out_48);
        }
        assert!(
            (15_995..=16_005).contains(&out_48.len()),
            "expected ~16000 samples from 48k stereo, got {}",
            out_48.len()
        );
        assert!(out_48.iter().all(|x| x.is_finite() && (-1.0..=1.0).contains(x)));
        assert!((0.45..=0.85).contains(&last_rms), "unexpected rms {last_rms}");

        // 2. 44.1 kHz mono -> 16 kHz mono (fractional ratio across uneven chunk boundaries)
        let mut rs_44 = Resampler16k::new(44_100, 1);
        let mono_44: Vec<f32> = (0..44_100)
            .map(|i| (2.0 * std::f32::consts::PI * 440.0 * (i as f32 / 44_100.0)).sin() * 0.6)
            .collect();
        let mut out_44 = Vec::new();
        for chunk in mono_44.chunks(512) {
            rs_44.process_f32(chunk, &mut out_44);
        }
        assert!(
            (15_990..=16_010).contains(&out_44.len()),
            "expected ~16000 samples from 44.1k mono, got {}",
            out_44.len()
        );
        assert!(out_44.iter().all(|x| x.is_finite() && (-1.0..=1.0).contains(x)));

        // 3. 16 kHz mono passthrough
        let mut rs_16 = Resampler16k::new(16_000, 1);
        let mut out_16 = Vec::new();
        rs_16.process_f32(&vec![0.25_f32; 16_000], &mut out_16);
        assert_eq!(out_16.len(), 16_000);
    }

    #[test]
    fn format_transcript_handles_latin_vietnamese_cjk_join_and_trailing_period() {
        let committed = [wp("Cách", false), wp("nấu", false)];
        let open = [wp("phở", false)];
        let tail = [wp("bò.", false)];
        assert_eq!(format_word_pieces(&committed, &open, &tail, true), "Cách nấu phở bò");
        assert_eq!(format_word_pieces(&committed, &open, &tail, false), "Cách nấu phở bò.");

        // Question mark and URLs are preserved
        assert_eq!(
            format_word_pieces(&[wp("Rust", false), wp("GPUI", false), wp("là", false), wp("gì?", false)], &[], &[], true),
            "Rust GPUI là gì?"
        );
        assert_eq!(
            format_word_pieces(&[wp("youtube.com/@rustlang", false)], &[], &[], true),
            "youtube.com/@rustlang"
        );

        // CJK characters with join = true have no spaces inserted between them
        let cjk = [wp("周", true), wp("杰", true), wp("伦", true), wp("。", true)];
        assert_eq!(format_word_pieces(&cjk, &[], &[], true), "周杰伦");

        // Pure whitespace or isolated punctuation burst returns empty
        assert_eq!(format_word_pieces(&[wp("  ", false), wp(".", true)], &[], &[], true), "");
    }

    #[test]
    fn sample_conversions_map_i16_and_u16_equilibrium_to_zero() {
        assert_eq!(i16_to_f32(0), 0.0);
        assert!((i16_to_f32(i16::MAX) - 1.0).abs() < 1e-3);
        assert!((i16_to_f32(i16::MIN) + 1.0).abs() < 1e-3);
        assert_eq!(u16_to_f32(32_768), 0.0);
        assert!((u16_to_f32(u16::MAX) - 1.0).abs() < 1e-3);
        assert!((u16_to_f32(0) + 1.0).abs() < 1e-3);
    }

    #[test]
    fn audio_frontend_removes_dc_rumble_and_boosts_quiet_speech_without_boosting_silence() {
        // 1. High-pass rejects DC offset almost completely after settle
        let mut fe_dc = AudioFrontend::new(TARGET_SAMPLE_RATE);
        let mut last = 0.0_f32;
        for _ in 0..4000 {
            last = fe_dc.process_sample(0.5);
        }
        assert!(last.abs() < 0.02, "DC offset should be attenuated, got {last}");

        // 2. Quiet 1 kHz speech (0.03 peak) gets softly boosted by AGC without clipping
        let mut fe_quiet = AudioFrontend::new(TARGET_SAMPLE_RATE);
        let mut out_peak = 0.0_f32;
        for i in 0..8000 {
            let x = (2.0 * std::f32::consts::PI * 1000.0 * (i as f32 / 16_000.0)).sin() * 0.03;
            let y = fe_quiet.process_sample(x);
            if i > 4000 {
                out_peak = out_peak.max(y.abs());
            }
        }
        assert!(out_peak > 0.08 && out_peak <= 0.35, "expected soft AGC boost on quiet speech, got {out_peak}");

        // 3. Background silence (0.001) stays unboosted (gain stays ~1.0)
        let mut fe_noise = AudioFrontend::new(TARGET_SAMPLE_RATE);
        let mut noise_peak = 0.0_f32;
        for i in 0..4000 {
            let x = (2.0 * std::f32::consts::PI * 1000.0 * (i as f32 / 16_000.0)).sin() * 0.001;
            let y = fe_noise.process_sample(x);
            if i > 2000 {
                noise_peak = noise_peak.max(y.abs());
            }
        }
        assert!(noise_peak < 0.002, "noise gate must not amplify silence, got {noise_peak}");
    }
}
