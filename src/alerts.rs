//! Decides what to show for a battery level: state, tooltip and alerts. No Windows calls here.
use crate::{settings::AppSettings, steps::StepTracker};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BatteryState {
    Charging,
    Full,
    OnBattery,
    Low,
}

/// One reading of the battery.
#[derive(Clone, Copy, Debug, Default)]
pub struct Reading {
    /// None when there is no battery, or Windows cannot tell the level.
    pub percent: Option<i32>,
    pub plugged_in: bool,
    /// The charger can be plugged in while the battery rests; then this is false.
    pub charging: bool,
    pub seconds_left: Option<u32>,
}

pub const LOW_TITLE: &str = "Battery low";
pub const CHARGED_TITLE: &str = "Battery charged";
const JUMP_THRESHOLD: i32 = 2;
/// Windows often reports two levels in turns (for example 100% and 99%). Stay "charged" until the
/// level falls this much below the "charged to" level, so the blinking does not stop and start.
const CHARGED_RELEASE_MARGIN: i32 = 3;

impl Reading {
    pub fn state(&self, s: &AppSettings) -> BatteryState {
        match self.percent {
            Some(p) if self.plugged_in && p >= 100 => BatteryState::Full,
            _ if self.charging => BatteryState::Charging,
            Some(p) if p <= s.low_threshold => BatteryState::Low,
            _ => BatteryState::OnBattery,
        }
    }

    /// The text for the icon. None means "draw the plug symbol".
    pub fn icon_text(&self, s: &AppSettings) -> Option<String> {
        match self.percent {
            None => Some("--".into()),
            Some(p) if self.plugged_in && p >= 100 && s.show_plug_when_full => None,
            Some(p) => Some(p.to_string()),
        }
    }

    pub fn tooltip(&self, health: Option<i32>) -> String {
        let Some(percent) = self.percent else {
            return "Battery: not found".into();
        };
        let mut tip = format!("Battery: {percent}%");
        match self.seconds_left {
            _ if self.plugged_in && self.charging => tip += " - plugged in, charging",
            _ if self.plugged_in => tip += " - plugged in, not charging",
            Some(left) if left > 0 => {
                tip += &format!(" - {} h {:02} min left", left / 3600, left / 60 % 60);
            }
            _ => tip += " - on battery",
        }
        if let Some(health) = health {
            tip += &format!(" (Health: {health}%)");
        }
        tip
    }
}

pub struct Alert {
    pub title: String,
    pub message: String,
    /// The state whose color to use (Low for a warning), or None for the normal color.
    pub color: Option<BatteryState>,
}

/// Remembers what was told already: each alert shows once and re-arms when the charger state or
/// the level moves back.
#[derive(Default)]
pub struct AlertTracker {
    low_shown: bool,
    charge_shown: bool,
    charged: bool,
    last_percent: Option<i32>,
    trend_start: Option<(Duration, i32)>,
    steps: StepTracker,
}

impl AlertTracker {
    /// The level can change a lot while the PC sleeps, so do not call that a jump.
    pub fn on_resume(&mut self) {
        self.last_percent = None;
        self.trend_start = None;
    }

    /// Charged: plugged in and at or above the "Alert me when charged to" level (also 100%).
    pub fn update_charged(&mut self, r: &Reading, s: &AppSettings) -> bool {
        let level = s.charge_alert_percent;
        self.charged = r.plugged_in
            && r.percent.is_some_and(|p| {
                p >= level || (self.charged && p >= level - CHARGED_RELEASE_MARGIN)
            });
        self.charged
    }

    /// The alerts for this reading. `now` is the time since any fixed moment.
    pub fn check(&mut self, r: &Reading, s: &AppSettings, now: Duration) -> Vec<Alert> {
        let mut alerts = Vec::new();
        let Some(percent) = r.percent else {
            return alerts;
        };
        let mut add = |title: &str, message: String, color| {
            alerts.push(Alert {
                title: title.into(),
                message,
                color,
            });
        };
        let mut shown = false;

        if r.plugged_in || percent > s.low_threshold {
            self.low_shown = false;
        } else if s.low_alert_enabled && !self.low_shown {
            self.low_shown = true;
            shown = true;
            add(
                LOW_TITLE,
                format!("Battery is at {percent}%. Plug in the charger."),
                Some(BatteryState::Low),
            );
        }

        if !r.plugged_in {
            self.charge_shown = false;
        } else if s.charge_alert_enabled && !self.charge_shown && percent >= s.charge_alert_percent
        {
            self.charge_shown = true;
            shown = true;
            add(
                CHARGED_TITLE,
                format!(
                    "Battery is at {percent}%. You can unplug the charger to help the battery last longer."
                ),
                Some(BatteryState::Charging),
            );
        }

        if let Some(previous) = self.last_percent.replace(percent)
            && s.jump_alert_enabled
            && (percent - previous).abs() > JUMP_THRESHOLD
        {
            shown = true;
            let message = format!("Battery went from {previous}% to {percent}%.");
            add("Battery level jumped", message, Some(BatteryState::Low));
        }

        // Always updated, so that turning the alert on later does not tell about an old step.
        let step = self.steps.update(percent);
        if let Some(step) = step.filter(|_| s.step_alert_enabled && !shown) {
            let message = if step == percent {
                format!("Battery is at {percent}%.")
            } else {
                format!("Battery passed {step}% and is now at {percent}%.")
            };
            add("Battery level", message, None);
        }

        if let Some((title, message)) = self.check_trend(percent, s, now) {
            add(&title, message, None);
        }
        alerts
    }

    /// Every N minutes, tells how much the level changed since the last report.
    fn check_trend(
        &mut self,
        percent: i32,
        s: &AppSettings,
        now: Duration,
    ) -> Option<(String, String)> {
        if !s.trend_alert_enabled {
            self.trend_start = None;
            return None;
        }
        let (start, from) = *self.trend_start.get_or_insert((now, percent));
        let minutes = now.saturating_sub(start).as_secs_f64() / 60.0;
        if minutes < f64::from(s.trend_alert_minutes) {
            return None;
        }
        self.trend_start = Some((now, percent));

        let change = percent - from;
        let sign = match change {
            1.. => "+",
            0 => "",
            _ => "-",
        };
        let minutes = (minutes * 10.0).round() / 10.0;
        Some((
            format!("Battery level at {percent}%"),
            format!(
                "{sign}{}% past {minutes} minutes from {from}%",
                change.abs()
            ),
        ))
    }
}

/// Puts the alerts of one check together, with the most important as the title. True = warning.
pub fn combine(alerts: Vec<Alert>) -> Option<(Alert, bool)> {
    let warning = alerts.iter().any(|a| a.color == Some(BatteryState::Low));
    let mut rest = alerts.into_iter();
    let mut first = rest.next()?;
    for a in rest {
        first.message += &format!("\n{}: {}", a.title, a.message);
    }
    if warning {
        first.color = Some(BatteryState::Low);
    }
    Some((first, warning))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(percent: i32, plugged_in: bool) -> Reading {
        Reading {
            percent: Some(percent),
            plugged_in,
            ..Reading::default()
        }
    }

    #[test]
    fn stays_charged_until_well_below_the_level() {
        let (s, mut t) = (AppSettings::default(), AlertTracker::default());
        let mut charged = |percent, plugged| t.update_charged(&reading(percent, plugged), &s);
        assert!(!charged(89, true));
        assert!(charged(90, true));
        assert!(charged(87, true));
        assert!(!charged(86, true));
        assert!(!charged(87, true));
        assert!(!charged(100, false));
    }

    #[test]
    fn combines_alerts_with_the_first_as_title_and_a_warning_color() {
        let alert = |title: &str, color| Alert {
            title: title.into(),
            message: "m".into(),
            color,
        };
        let both = vec![
            alert("A", Some(BatteryState::Charging)),
            alert("B", Some(BatteryState::Low)),
        ];
        let (first, warning) = combine(both).unwrap();
        assert_eq!(
            (first.title.as_str(), first.message.as_str()),
            ("A", "m\nB: m")
        );
        assert_eq!((first.color, warning), (Some(BatteryState::Low), true));
        assert!(combine(Vec::new()).is_none());
    }

    #[test]
    fn full_shows_the_plug_only_when_plugged_in() {
        let s = AppSettings::default();
        assert_eq!(reading(100, true).icon_text(&s), None);
        assert_eq!(reading(100, true).state(&s), BatteryState::Full);
        assert_eq!(reading(100, false).icon_text(&s).as_deref(), Some("100"));
        assert_eq!(reading(30, false).state(&s), BatteryState::Low);
        assert_eq!(Reading::default().icon_text(&s).as_deref(), Some("--"));
    }

    #[test]
    fn sleeping_is_not_a_jump() {
        let (s, mut t) = (AppSettings::default(), AlertTracker::default());
        t.check(&reading(79, false), &s, Duration::ZERO);
        t.on_resume();
        assert!(t.check(&reading(73, false), &s, Duration::ZERO).is_empty());
        assert_eq!(
            t.check(&reading(66, false), &s, Duration::ZERO)[0].title,
            "Battery level jumped"
        );
    }
}
