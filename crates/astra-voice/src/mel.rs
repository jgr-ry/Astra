//! The sound as Whisper hears it: 16 kHz mono, turned into a log-mel
//! spectrogram by candle with these filters (librosa's, Slaney scale and
//! norm, the ones the model was trained with). Computed here rather than
//! shipped as a blob.

/// The rate the model wants (and the microphone is asked for).
pub const SAMPLE_RATE: usize = 16_000;
const N_FFT: usize = 400;

/// `librosa.filters.mel(sr=16000, n_fft=400, n_mels)`, row by row
/// (`n_mels` × 201).
pub fn mel_filters(n_mels: usize) -> Vec<f32> {
    let sr = SAMPLE_RATE as f64;
    let n_freqs = N_FFT / 2 + 1;
    // The Slaney mel scale: linear below 1 kHz, logarithmic above.
    let f_sp = 200.0 / 3.0;
    let min_log_hz = 1000.0;
    let min_log_mel = min_log_hz / f_sp;
    let logstep = 6.4f64.ln() / 27.0;
    let hz_to_mel = |f: f64| {
        if f >= min_log_hz {
            min_log_mel + (f / min_log_hz).ln() / logstep
        } else {
            f / f_sp
        }
    };
    let mel_to_hz = |m: f64| {
        if m >= min_log_mel {
            min_log_hz * (logstep * (m - min_log_mel)).exp()
        } else {
            f_sp * m
        }
    };
    let (lo, hi) = (hz_to_mel(0.0), hz_to_mel(sr / 2.0));
    let edges: Vec<f64> = (0..n_mels + 2)
        .map(|i| mel_to_hz(lo + (hi - lo) * i as f64 / (n_mels + 1) as f64))
        .collect();
    let mut w = vec![0f32; n_mels * n_freqs];
    for i in 0..n_mels {
        let enorm = 2.0 / (edges[i + 2] - edges[i]);
        for k in 0..n_freqs {
            let f = k as f64 * sr / N_FFT as f64;
            let lower = (f - edges[i]) / (edges[i + 1] - edges[i]);
            let upper = (edges[i + 2] - f) / (edges[i + 2] - edges[i + 1]);
            w[i * n_freqs + k] = (lower.min(upper).max(0.0) * enorm) as f32;
        }
    }
    w
}

/// How many spectrogram frames (10 ms each) the encoder reads for `samples`:
/// the recording and a margin, never less than 15 s nor more than Whisper's
/// 30 s window. A short command read in a 15 s window is recognised as well
/// and twice as quick as in the full 30 s; in 10 s the model tends to write it
/// several times over ("Pon un temporizador de 10 minutos. Pon un…").
pub fn frames_for(samples: usize) -> usize {
    let frames = samples / (SAMPLE_RATE / 100) + 200;
    (frames.div_ceil(100) * 100).clamp(1500, 3000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_filters_are_librosas() {
        // Values of the filters the model was trained with (OpenAI's
        // `mel_filters.npz`, as candle ships them).
        let w = mel_filters(80);
        assert_eq!(w.len(), 80 * 201);
        let at = |row: usize, k: usize| w[row * 201 + k];
        for (row, k, want) in [
            (0, 1, 0.024_862_595_f32),
            (9, 9, 0.017_917_397),
            (9, 10, 0.006_945_197),
            (40, 43, 0.014_735_566),
            (60, 93, 0.006_591_093),
            (79, 189, 0.001_765_726_8),
            (79, 190, 0.002_232_055),
        ] {
            assert!((at(row, k) - want).abs() < 1e-7, "{row},{k}: {} vs {want}", at(row, k));
        }
        assert_eq!(at(0, 2), 0.0);
        assert_eq!(at(79, 200), 0.0);
        let sum: f64 = w.iter().map(|v| f64::from(*v)).sum();
        assert!((sum - 1.999_024_092).abs() < 1e-5, "{sum}");
    }

    #[test]
    fn the_window_fits_the_recording() {
        assert_eq!(frames_for(0), 1500);
        // Three seconds: still the shortest window.
        assert_eq!(frames_for(3 * SAMPLE_RATE), 1500);
        // Twenty seconds: the recording and a margin, in whole seconds.
        assert_eq!(frames_for(20 * SAMPLE_RATE), 2200);
        assert_eq!(frames_for(30 * SAMPLE_RATE), 3000);
        assert_eq!(frames_for(60 * SAMPLE_RATE), 3000);
    }
}
