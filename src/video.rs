//! Opções locais da sessão e amostras emitidas pelo contador do scrcpy.
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

pub const MAX_BITRATE_MBPS: u8 = 32;

/// Maior taxa inteira que cabe na meta se o encoder mantiver a taxa solicitada.
pub fn rate_for_budget(megabytes: u32, duration: Duration) -> Option<u8> {
    // Unidades decimais. A divisão inteira evita arredondar para cima na fronteira.
    let rate = (u128::from(megabytes) * 8_000_000_000).checked_div(duration.as_nanos())?;
    (rate > 0).then_some(rate.min(u128::from(MAX_BITRATE_MBPS)) as u8)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Codec {
    #[default]
    H264,
    H265,
    Av1,
    Vp8,
    Vp9,
}

impl Codec {
    pub const ALL: [Self; 5] = [Self::H264, Self::H265, Self::Av1, Self::Vp8, Self::Vp9];

    pub fn label(self) -> &'static str {
        match self {
            Self::H264 => "H.264",
            Self::H265 => "H.265 / HEVC",
            Self::Av1 => "AV1",
            Self::Vp8 => "VP8",
            Self::Vp9 => "VP9",
        }
    }

    pub fn argument(self) -> &'static str {
        match self {
            Self::H264 => "--video-codec=h264",
            Self::H265 => "--video-codec=h265",
            Self::Av1 => "--video-codec=av1",
            Self::Vp8 => "--video-codec=vp8",
            Self::Vp9 => "--video-codec=vp9",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FrameSample {
    pub fps: u32,
    pub skipped: u32,
    pub at: Instant,
}

impl FrameSample {
    pub fn parse(line: &str) -> Option<Self> {
        let report = line.trim().strip_prefix("INFO: ")?;
        let (fps, detail) = report.split_once(" fps")?;
        let skipped = if detail.is_empty() {
            0
        } else {
            detail
                .strip_prefix(" (+")?
                .strip_suffix(" frames skipped)")?
                .parse()
                .ok()?
        };
        Some(Self {
            fps: fps.parse().ok()?,
            skipped,
            at: Instant::now(),
        })
    }
}

#[derive(Default)]
pub struct FrameHistory(VecDeque<FrameSample>);

impl FrameHistory {
    pub const CAPACITY: usize = 30;

    pub fn push(&mut self, sample: FrameSample) {
        if self.0.len() == Self::CAPACITY {
            self.0.pop_front();
        }
        self.0.push_back(sample);
    }

    pub fn current(&self, now: Instant) -> Option<FrameSample> {
        self.0
            .back()
            .copied()
            .filter(|s| now.saturating_duration_since(s.at) < Duration::from_secs(3))
    }

    pub fn samples(&self) -> &VecDeque<FrameSample> {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn budget_rate_rounds_down_at_exact_decimal_megabyte_boundaries() {
        let half_hour = Duration::from_secs(1800);
        assert_eq!(rate_for_budget(224, half_hour), None);
        assert_eq!(rate_for_budget(225, half_hour), Some(1));
        assert_eq!(rate_for_budget(1000, half_hour), Some(4));
        assert_eq!(rate_for_budget(15, Duration::from_secs(60)), Some(2));
        assert_eq!(
            rate_for_budget(15, Duration::from_nanos(60_000_000_001)),
            Some(1)
        );
    }

    #[test]
    fn budget_rate_never_exceeds_manual_limit_or_accepts_zero_duration() {
        assert_eq!(rate_for_budget(u32::MAX, Duration::from_secs(1)), Some(32));
        assert_eq!(rate_for_budget(1000, Duration::ZERO), None);
        assert_eq!(rate_for_budget(0, Duration::from_secs(60)), None);
    }

    #[test]
    fn scrcpy_fps_accepts_idle_and_skipped_frames_but_not_unrelated_logs() {
        let idle = FrameSample::parse("INFO: 0 fps\r\n").unwrap();
        assert_eq!((idle.fps, idle.skipped), (0, 0));
        let busy = FrameSample::parse("INFO: 57 fps (+3 frames skipped)").unwrap();
        assert_eq!((busy.fps, busy.skipped), (57, 3));
        for line in [
            "ERROR: 60 fps",
            "INFO: 60 fps (test)",
            "INFO: 50 fps (+-1 frames skipped)",
            "INFO: 30 fps extra",
            "INFO: FPS counter started",
        ] {
            assert!(FrameSample::parse(line).is_none(), "{line}");
        }
    }

    #[test]
    fn history_is_bounded_and_freshness_uses_capture_time() {
        let mut history = FrameHistory::default();
        let start = Instant::now();
        for fps in 0..35 {
            history.push(FrameSample {
                fps,
                skipped: 0,
                at: start,
            });
        }
        assert_eq!(history.samples().len(), 30);
        assert_eq!(history.samples()[0].fps, 5);
        assert_eq!(history.current(start).unwrap().fps, 34);
        assert!(history.current(start + Duration::from_secs(3)).is_none());
    }
}
