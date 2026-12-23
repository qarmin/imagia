//! Pictures that change by themselves: the folder as a film or a presentation, and the frames of an animation.

/// The folder as a film runs at 25 pictures a second.
const FILM_STEP_MS: u64 = 40;
const PRESENTATION_STEP_MS: u64 = 6000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Playing {
    #[default]
    Nothing,
    Film,
    Presentation,
    Shuffled,
}

impl Playing {
    pub const fn step_ms(self) -> Option<u64> {
        match self {
            Self::Nothing => None,
            Self::Film => Some(FILM_STEP_MS),
            Self::Presentation | Self::Shuffled => Some(PRESENTATION_STEP_MS),
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Nothing => "",
            Self::Film => " : Playing",
            Self::Presentation => " : Presenting",
            Self::Shuffled => " : Presenting Shuffled",
        }
    }
}

/// Every index of a folder once in a random order, then again in another one.
#[derive(Clone, Debug, Default)]
pub struct Shuffle {
    left: Vec<usize>,
}

impl Shuffle {
    pub fn clear(&mut self) {
        self.left.clear();
    }

    /// The next index below `count`, without taking it.
    pub fn peek(&mut self, count: usize) -> Option<usize> {
        self.left.retain(|index| *index < count);
        if self.left.is_empty() {
            self.left = (0..count).collect();
            fastrand::shuffle(&mut self.left);
        }
        self.left.last().copied()
    }

    pub fn take(&mut self, count: usize) -> Option<usize> {
        self.peek(count)?;
        self.left.pop()
    }
}

/// When the next step is due: a late step does not shift the ones after it, but a pause is not caught up either.
#[derive(Clone, Copy, Debug, Default)]
pub struct Beat {
    due_ms: u64,
}

impl Beat {
    /// Starts counting now; the wait until the first step.
    pub fn start(&mut self, now_ms: u64, step_ms: u64) -> u64 {
        self.due_ms = now_ms + step_ms;
        step_ms
    }

    /// The step due was made; the wait until the next one.
    pub fn next(&mut self, now_ms: u64, step_ms: u64) -> u64 {
        self.due_ms = (self.due_ms + step_ms).max(now_ms);
        self.due_ms - now_ms
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shuffle_shows_everything_before_it_repeats() {
        let mut shuffle = Shuffle::default();
        let mut round: Vec<_> = (0..20).map(|_| shuffle.take(20).unwrap()).collect();
        round.sort_unstable();
        assert_eq!(round, (0..20).collect::<Vec<_>>());
        assert!(shuffle.take(20).is_some());
        assert_eq!(shuffle.take(0), None);
        assert_eq!(shuffle.peek(1), Some(0), "a folder that shrank leaves no index behind");
    }

    #[test]
    fn a_late_step_is_made_up_for_and_a_long_pause_is_not() {
        let mut beat = Beat::default();
        assert_eq!(beat.start(100, 40), 40);
        assert_eq!(beat.next(150, 40), 30);
        assert_eq!(beat.next(5000, 40), 0);
        assert_eq!(beat.next(5000, 40), 40);
    }
}
