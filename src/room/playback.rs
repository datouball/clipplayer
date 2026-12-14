use crate::{player::Player, Result};
use serde::{Deserialize, Serialize};

// The peer cannot send generic mpv commands or load local files.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub(super) enum Control {
    Toggle,
    Pause,
    Seek(f64),
    Skip(f64),
    Speed(f64),
    Previous,
    Next,
    Back,
    Forward,
    Repeat,
}
impl Control {
    pub fn parse(op: &str, value: &str) -> Option<Self> {
        Some(match op {
            "toggle" => Self::Toggle,
            "pause" => Self::Pause,
            "seek" => Self::Seek(value.parse().ok()?),
            "skip" => Self::Skip(value.parse().ok()?),
            "speed" => Self::Speed(value.parse().ok()?),
            "previous" => Self::Previous,
            "next" => Self::Next,
            "back" => Self::Back,
            "forward" => Self::Forward,
            "repeat" => Self::Repeat,
            _ => return None,
        })
    }
    pub fn apply(self, p: &mut Player) -> Result<()> {
        match self {
            Self::Pause => p.put("pause", "yes"),
            Self::Seek(t) => p.action("seek", &t.clamp(0., p.num("duration").max(0.)).to_string()),
            Self::Skip(t) => p.action("skip", &t.clamp(-300., 300.).to_string()),
            Self::Speed(v) => p.action("speed", &v.to_string()),
            op => p.action(
                match op {
                    Self::Toggle => "toggle",
                    Self::Previous => "previous",
                    Self::Next => "next",
                    Self::Back => "back",
                    Self::Forward => "forward",
                    Self::Repeat => "repeat",
                    _ => unreachable!(),
                },
                "",
            ),
        }
    }
}
#[derive(Serialize, Deserialize, Debug, Clone)]
pub(super) struct Timeline {
    time: f64,
    paused: bool,
    speed: f64,
    repeat: Option<(f64, f64)>,
}
impl Timeline {
    pub fn sample(p: &Player) -> Self {
        let b = p.num("ab-loop-b");
        Self {
            time: p.num("time-pos"),
            paused: p.prop("pause") == "yes" || p.prop("eof-reached") == "yes",
            speed: p.num("speed"),
            repeat: (b > 0.).then(|| (p.num("ab-loop-a"), b)),
        }
    }
    pub fn follow(&self, p: &Player, delay: f64) -> Result<()> {
        let local = Self::sample(p);
        let speed = self.speed.clamp(0.25, 4.);
        let end = p.num("duration").max(0.);
        let mut target = self.time;
        if !self.paused {
            target += speed * delay.clamp(0., 0.4)
        }
        if self.paused && !local.paused {
            p.put("pause", "yes")?
        }
        if (local.speed - speed).abs() > 0.0001 {
            p.put("speed", &speed.to_string())?
        }
        if local.repeat != self.repeat {
            p.clear_loop()?;
            if let Some((a, b)) = self.repeat {
                if a < 0. || b <= a || b > end + 1. {
                    return Err("复读范围无效".into());
                }
                p.put("ab-loop-a", &a.to_string())?;
                p.put("ab-loop-b", &b.to_string())?;
            }
        }
        if let Some((a, b)) = self.repeat {
            if target > b {
                target = a
            }
        }
        let delta = (local.time - target).abs();
        let tolerance = if self.paused { 0.025 } else { 0.22 };
        if delta > tolerance && p.prop("seeking") != "yes" {
            p.cmd(&["seek", &target.clamp(0., end).to_string(), "absolute+exact"])?;
        }
        if !self.paused && local.paused {
            p.put("pause", "no")?
        }
        Ok(())
    }
}
