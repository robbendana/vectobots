//! Zero-key local speech synthesis driver (`piper` CLI + WAV resampler with browser SpeechSynthesis fallback).

use std::path::Path;
use std::process::Stdio;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalTtsMode {
    Piper,
    Browser,
}

impl LocalTtsMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Piper => "piper",
            Self::Browser => "browser",
        }
    }
}

#[derive(Clone, Debug)]
pub struct LocalSpeech {
    pub mode: LocalTtsMode,
    piper_bin: Option<String>,
    model_path: Option<String>,
}

impl LocalSpeech {
    pub fn from_env() -> Self {
        let bin = std::env::var("PIPER_BIN")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| crate::screen::on_path("piper").then(|| "piper".to_string()));
        let model = std::env::var("PIPER_VOICE_MODEL")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && Path::new(s).is_file());
        match (bin, model) {
            (Some(b), Some(m)) => Self { mode: LocalTtsMode::Piper, piper_bin: Some(b), model_path: Some(m) },
            _ => Self { mode: LocalTtsMode::Browser, piper_bin: None, model_path: None },
        }
    }

    pub fn browser_only() -> Self {
        Self { mode: LocalTtsMode::Browser, piper_bin: None, model_path: None }
    }

    /// Synthesize 24 kHz mono s16le PCM via local `piper` binary when configured; returns `None` when using browser TTS.
    pub async fn synthesize(&self, text: &str, speed: f64) -> Option<Vec<u8>> {
        if self.mode != LocalTtsMode::Piper {
            return None;
        }
        let bin = self.piper_bin.as_deref()?;
        let model = self.model_path.as_deref()?;
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Some(Vec::new());
        }
        let len_scale = format!("{:.2}", (1.0 / speed.clamp(0.8, 1.25)));
        let mut child = Command::new(bin)
            .args(["--model", model, "--length_scale", &len_scale, "--output_file", "-", "--quiet"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .ok()?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(trimmed.as_bytes()).await;
            let _ = stdin.write_all(b"\n").await;
        }
        let out = tokio::time::timeout(std::time::Duration::from_secs(15), child.wait_with_output())
            .await
            .ok()?
            .ok()?;
        if !out.status.success() || out.stdout.len() < 44 {
            return None;
        }
        wav_to_pcm24k(&out.stdout)
    }
}

/// Convert uncompressed PCM16 WAV bytes (1 or 2 channels, any sample rate) into 24 kHz mono s16le PCM.
pub fn wav_to_pcm24k(wav: &[u8]) -> Option<Vec<u8>> {
    if wav.len() < 44 || &wav[..4] != b"RIFF" || &wav[8..12] != b"WAVE" {
        return None;
    }
    let mut pos = 12usize;
    let mut sample_rate = 22_050u32;
    let mut channels = 1u16;
    let mut data: Option<&[u8]> = None;
    while pos + 8 <= wav.len() {
        let id = &wav[pos..pos + 4];
        let size = u32::from_le_bytes(wav[pos + 4..pos + 8].try_into().ok()?) as usize;
        let body_start = pos + 8;
        let body_end = body_start.checked_add(size)?.min(wav.len());
        if id == b"fmt " && body_end - body_start >= 16 {
            let audio_fmt = u16::from_le_bytes([wav[body_start], wav[body_start + 1]]);
            if audio_fmt != 1 {
                return None;
            }
            channels = u16::from_le_bytes([wav[body_start + 2], wav[body_start + 3]]).max(1);
            sample_rate = u32::from_le_bytes(wav[body_start + 4..body_start + 8].try_into().ok()?).max(8_000);
        } else if id == b"data" {
            data = Some(&wav[body_start..body_end]);
        }
        pos = body_start + size + (size & 1);
    }
    let pcm = data?;
    let frame_bytes = channels as usize * 2;
    let frames = pcm.len() / frame_bytes;
    if frames == 0 {
        return Some(Vec::new());
    }
    let mono: Vec<i16> = (0..frames)
        .map(|i| {
            let off = i * frame_bytes;
            let mut sum = 0i32;
            for c in 0..channels as usize {
                sum += i16::from_le_bytes([pcm[off + c * 2], pcm[off + c * 2 + 1]]) as i32;
            }
            (sum / channels as i32) as i16
        })
        .collect();
    if sample_rate == 24_000 {
        let mut out = Vec::with_capacity(mono.len() * 2);
        for s in mono {
            out.extend_from_slice(&s.to_le_bytes());
        }
        return Some(out);
    }
    let out_frames = ((mono.len() as u64 * 24_000) / sample_rate as u64).max(1) as usize;
    let mut out = Vec::with_capacity(out_frames * 2);
    for i in 0..out_frames {
        let src_pos = (i as f64) * (sample_rate as f64) / 24_000.0;
        let i0 = (src_pos.floor() as usize).min(mono.len() - 1);
        let i1 = (i0 + 1).min(mono.len() - 1);
        let frac = src_pos - (i0 as f64);
        let val = (mono[i0] as f64) + ((mono[i1] - mono[i0]) as f64) * frac;
        let clamped = val.round().clamp(i16::MIN as f64, i16::MAX as f64) as i16;
        out.extend_from_slice(&clamped.to_le_bytes());
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_wav(rate: u32, samples: &[i16]) -> Vec<u8> {
        let data_len = (samples.len() * 2) as u32;
        let mut v = Vec::with_capacity(44 + data_len as usize);
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&(36 + data_len).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes()); // PCM
        v.extend_from_slice(&1u16.to_le_bytes()); // mono
        v.extend_from_slice(&rate.to_le_bytes());
        v.extend_from_slice(&(rate * 2).to_le_bytes());
        v.extend_from_slice(&2u16.to_le_bytes());
        v.extend_from_slice(&16u16.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&data_len.to_le_bytes());
        for s in samples {
            v.extend_from_slice(&s.to_le_bytes());
        }
        v
    }

    #[test]
    fn resamples_wav_to_24k_mono_pcm() {
        let wav = test_wav(12_000, &[0, 1000, 2000, 3000]);
        let pcm = wav_to_pcm24k(&wav).expect("valid wav");
        assert_eq!(pcm.len(), 8 * 2);
        assert!(wav_to_pcm24k(b"not-wav").is_none());
    }

    #[test]
    fn browser_fallback_mode_returns_none_without_piper() {
        let loc = LocalSpeech::browser_only();
        assert_eq!(loc.mode, LocalTtsMode::Browser);
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        assert!(rt.block_on(loc.synthesize("Hello there.", 1.0)).is_none());
    }
}
