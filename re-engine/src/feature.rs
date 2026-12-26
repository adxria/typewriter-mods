//! Keeps errors away from the game.

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::atomic::{AtomicU32, Ordering},
};

use crate::{Result, api};

/// Errors without a success in between before a feature is switched off.
const MAX_ERRORS: u32 = 5;

/// A part of a mod that can fail without affecting the rest.
pub struct Feature {
    name: &'static str,
    errors: AtomicU32,
}

impl Feature {
    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            errors: AtomicU32::new(0),
        }
    }

    /// Does the work unless the feature is switched off. Errors and panics stop
    /// here. A callback without an error can also mean that there was nothing to
    /// do, so only [`Self::succeeded`] forgets earlier errors.
    pub fn run(&self, work: impl FnOnce() -> Result<()>) {
        if self.is_off() {
            return;
        }
        let result = catch_unwind(AssertUnwindSafe(work))
            .unwrap_or_else(|_| Err("the code panicked".to_owned()));
        if let Err(error) = result
            && self.errors.fetch_add(1, Ordering::Relaxed) + 1 == MAX_ERRORS
        {
            api::log_error(&format!("{} is switched off: {error}", self.name));
        }
    }

    /// The feature has done what it is for.
    pub fn succeeded(&self) {
        self.errors.store(0, Ordering::Relaxed);
    }

    /// Prepares the feature. It is switched off at once if that fails, which
    /// happens when an update of the game renames something.
    pub fn start(&self, setup: impl FnOnce() -> Result<()>) {
        let result = catch_unwind(AssertUnwindSafe(setup))
            .unwrap_or_else(|_| Err("the code panicked".to_owned()));
        if let Err(error) = result {
            self.errors.store(MAX_ERRORS, Ordering::Relaxed);
            api::log_error(&format!("{} does not work: {error}", self.name));
        }
    }

    fn is_off(&self) -> bool {
        self.errors.load(Ordering::Relaxed) >= MAX_ERRORS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_errors_switch_a_feature_off() {
        let feature = Feature::new("test");
        for _ in 0..MAX_ERRORS {
            assert!(!feature.is_off());
            feature.run(|| Err("broken".to_owned()));
            // Nothing to do is no success.
            feature.run(|| Ok(()));
        }
        assert!(feature.is_off());
        feature.run(|| unreachable!("the feature is off"));
    }

    #[test]
    fn a_success_forgets_earlier_errors() {
        let feature = Feature::new("test");
        for _ in 0..MAX_ERRORS * 3 {
            feature.run(|| Err("broken".to_owned()));
            feature.run(|| Ok(()));
            feature.succeeded();
        }
        assert!(!feature.is_off());
    }

    #[test]
    fn panics_count_as_errors() {
        let feature = Feature::new("test");
        for _ in 0..MAX_ERRORS {
            feature.run(|| panic!("on purpose"));
        }
        assert!(feature.is_off());
    }

    #[test]
    fn a_failed_start_switches_a_feature_off() {
        let feature = Feature::new("test");
        feature.start(|| Err("missing".to_owned()));
        assert!(feature.is_off());
    }
}
