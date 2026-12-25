//! Oblivion MP3 voice decode and 48 kHz Lanczos-4 sinc resampling regression tests.

use std::path::{Path, PathBuf};

fn oblivion_data_dir() -> Option<PathBuf> {
    let p = std::env::var("NVF_OBLIVION_DATA").ok()?;
    let pb = PathBuf::from(p);
    if pb.join("Oblivion.esm").is_file() {
        Some(pb)
    } else if pb.join("Data").join("Oblivion.esm").is_file() {
        Some(pb.join("Data"))
    } else {
        None
    }
}

fn open_oblivion_vfs(data: &Path) -> fnv_vfs::Vfs {
    let bsas: Vec<String> = [
        "Oblivion - Meshes.bsa",
        "Oblivion - Misc.bsa",
        "Oblivion - Voices1.bsa",
        "Oblivion - Voices2.bsa",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    fnv_vfs::Vfs::open(data, &bsas).expect("open Oblivion VFS")
}

#[test]
fn sinc_resampler_preserves_sine_frequency_and_amplitude() {
    let in_rate = 44_100u32;
    let out_rate = 48_000u32;
    let freq = 440.0f64;
    let frames = 4410usize; // 0.1 s
    let samples: Vec<f32> = (0..frames)
        .map(|i| (std::f64::consts::TAU * freq * (i as f64) / f64::from(in_rate)).sin() as f32 * 0.5)
        .collect();
    let src = nvf_play::sfx::PcmSound::from_samples(samples, 1, in_rate);
    let dst = src.resampled(out_rate);
    assert_eq!(dst.channels(), 1);
    assert_eq!(dst.rate(), out_rate);
    assert!((dst.seconds() - 0.1).abs() < 0.002, "duration drift: {}", dst.seconds());
    let s = dst.samples();
    assert!(s.iter().all(|v| v.is_finite() && v.abs() <= 1.0));
    let rms = (s.iter().map(|&v| f64::from(v) * f64::from(v)).sum::<f64>() / s.len() as f64).sqrt();
    let expected_rms = 0.5 / std::f64::consts::SQRT_2;
    assert!((rms - expected_rms).abs() < 0.01, "RMS drift: got {rms:.4} expected {expected_rms:.4}");
    // Count positive-going zero crossings across interior 80% to confirm exact pitch preservation.
    let lo = s.len() / 10;
    let hi = s.len() - lo;
    let crossings = s[lo..hi].windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
    let measured_hz = crossings as f64 / ((hi - lo) as f64 / f64::from(out_rate));
    assert!((measured_hz - freq).abs() < 15.0, "pitch shifted: {measured_hz:.1} Hz vs {freq} Hz");
}

#[test]
fn installed_oblivion_mp3_voices_decode_and_resample_cleanly() {
    let Some(data) = oblivion_data_dir() else { return };
    let vfs = open_oblivion_vfs(&data);
    for path in [
        r"sound\voice\oblivion.esm\high elf\m\charactergen_chargentaunt2_0003334e_1.mp3",
        r"sound\voice\oblivion.esm\imperial\m\generic_hit_0002379c_1.mp3",
        r"sound\voice\oblivion.esm\imperial\m\generic_assault_00062500_1.mp3",
        r"sound\voice\oblivion.esm\imperial\m\nqdguard_greeting_0018bc8d_1.mp3",
        r"sound\voice\oblivion.esm\nord\m\crime_greeting_0002a370_1.mp3",
    ] {
        let bytes = vfs.read(path).expect("voice exists").expect("read voice");
        assert!(nvf_play::sfx::playable(&bytes).is_ok(), "{path} must be playable");
        let pcm = nvf_play::sfx::PcmSound::from_encoded_voice_with_hint(bytes, Some("mp3"))
            .expect("decode Oblivion MP3");
        assert_eq!(pcm.channels(), 1, "{path} should be mono");
        assert!(matches!(pcm.rate(), 44_100 | 48_000), "{path} unexpected rate {}", pcm.rate());
        let dry_secs = pcm.seconds();
        let dry_rms = (pcm.samples().iter().map(|&v| f64::from(v) * f64::from(v)).sum::<f64>()
            / pcm.samples().len().max(1) as f64)
            .sqrt();
        let resampled = pcm.resampled(48_000);
        assert_eq!(resampled.rate(), 48_000);
        assert_eq!(resampled.channels(), 1);
        assert!((resampled.seconds() - dry_secs).abs() < 0.005);
        assert!(resampled.samples().iter().all(|v| v.is_finite() && v.abs() <= 1.0));
        let rs_rms = (resampled.samples().iter().map(|&v| f64::from(v) * f64::from(v)).sum::<f64>()
            / resampled.samples().len().max(1) as f64)
            .sqrt();
        assert!(
            (rs_rms - dry_rms).abs() / dry_rms.max(1e-6) < 0.02,
            "{path} resample RMS drifted: dry={dry_rms:.4} rs={rs_rms:.4}"
        );
    }
}
