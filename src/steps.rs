//! Finds out when the battery level reaches or passes a 10% step (100, 90 ... 10), also when the
//! level skips the exact number, for example from 71% to 69% or while the PC sleeps.

/// The level can go back and forth around a step (80, 81, 80). Tell about the same step again
/// only after the level was more than this far away from it.
const REPEAT_MARGIN: i32 = 3;

#[derive(Default)]
pub struct StepTracker {
    previous: Option<i32>,
    last_step: Option<i32>,
}

impl StepTracker {
    /// Returns the step to tell about, or None. The first call only records the level.
    pub fn update(&mut self, percent: i32) -> Option<i32> {
        let Some(from) = self.previous.replace(percent) else {
            self.last_step = (percent % 10 == 0).then_some(percent);
            return None;
        };

        // The step nearest to the new level, if several were passed at once.
        let (step, passed) = if percent < from {
            let step = (percent + 9) / 10 * 10;
            (step, step < from)
        } else {
            let step = percent / 10 * 10;
            (step, step > from)
        };
        if passed && step >= 10 && Some(step) != self.last_step {
            self.last_step = Some(step);
            return Some(step);
        }
        if self
            .last_step
            .is_some_and(|last| (percent - last).abs() > REPEAT_MARGIN)
        {
            self.last_step = None;
        }
        None
    }
}
