//! State of data loaded from the server, and when to refresh it.

use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Default)]
pub enum Loadable<T> {
    #[default]
    Idle,
    Loading {
        previous: Option<T>,
    },
    Loaded(T),
    Failed {
        error: String,
        previous: Option<T>,
    },
}

impl<T> Loadable<T> {
    /// Marks a load as started, keeping the current value visible.
    pub fn start(&mut self) {
        let previous = match std::mem::take(self) {
            Loadable::Loaded(v) => Some(v),
            Loadable::Loading { previous } | Loadable::Failed { previous, .. } => previous,
            Loadable::Idle => None,
        };
        *self = Loadable::Loading { previous };
    }
    /// Records the result of a load.
    pub fn finish(&mut self, result: Result<T, String>) {
        *self = match result {
            Ok(v) => Loadable::Loaded(v),
            Err(error) => {
                let previous = match std::mem::take(self) {
                    Loadable::Loaded(v) => Some(v),
                    Loadable::Loading { previous } | Loadable::Failed { previous, .. } => previous,
                    Loadable::Idle => None,
                };
                Loadable::Failed { error, previous }
            }
        };
    }
    pub fn value(&self) -> Option<&T> {
        match self {
            Loadable::Loaded(v) => Some(v),
            Loadable::Loading { previous } | Loadable::Failed { previous, .. } => previous.as_ref(),
            Loadable::Idle => None,
        }
    }
    pub fn is_loading(&self) -> bool {
        matches!(self, Loadable::Loading { .. })
    }
    pub fn error(&self) -> Option<&str> {
        match self {
            Loadable::Failed { error, .. } => Some(error),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RefreshPolicy {
    pub interval: Duration,
    pub paused: bool,
}

impl Default for RefreshPolicy {
    fn default() -> Self {
        Self {
            interval: Duration::from_secs(5),
            paused: false,
        }
    }
}

impl RefreshPolicy {
    pub fn should_refresh(
        &self,
        last: Instant,
        now: Instant,
        visible: bool,
        loading: bool,
    ) -> bool {
        visible && !loading && !self.paused && now.saturating_duration_since(last) >= self.interval
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loadable_keeps_previous_while_reloading() {
        let mut l = Loadable::Idle;
        l.start();
        assert!(l.is_loading());
        assert_eq!(l.value(), None);
        l.finish(Ok(1));
        assert_eq!(l, Loadable::Loaded(1));
        l.start();
        assert_eq!(l.value(), Some(&1));
        assert!(l.is_loading());
    }

    #[test]
    fn loadable_failure_keeps_previous() {
        let mut l = Loadable::Loaded(1);
        l.start();
        l.finish(Err("boom".into()));
        assert_eq!(l.error(), Some("boom"));
        assert_eq!(l.value(), Some(&1));
        l.start();
        assert_eq!(l.value(), Some(&1));
        l.finish(Ok(2));
        assert_eq!(l.value(), Some(&2));
    }

    #[test]
    fn refresh_only_when_visible_and_idle() {
        let p = RefreshPolicy::default();
        let t0 = Instant::now();
        let t5 = t0 + Duration::from_secs(5);
        let t4 = t0 + Duration::from_secs(4);
        assert!(p.should_refresh(t0, t5, true, false));
        assert!(!p.should_refresh(t0, t4, true, false));
        assert!(!p.should_refresh(t0, t5, false, false));
        assert!(!p.should_refresh(t0, t5, true, true));
        let paused = RefreshPolicy { paused: true, ..p };
        assert!(!paused.should_refresh(t0, t5, true, false));
    }
}
