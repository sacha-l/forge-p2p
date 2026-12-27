//! When to layer-split across the mesh vs run local-only.

use std::fmt;
use std::str::FromStr;

/// `--split` policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
#[value(rename_all = "lower")]
pub enum SplitMode {
    /// Split only when the fit check says the model does not fit here.
    Auto,
    /// Always wait for helpers and pass `--rpc`.
    Always,
    /// Never split; local-only.
    Never,
}

impl SplitMode {
    pub fn as_str(self) -> &'static str {
        match self {
            SplitMode::Auto => "auto",
            SplitMode::Always => "always",
            SplitMode::Never => "never",
        }
    }
}

impl fmt::Display for SplitMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for SplitMode {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Ok(SplitMode::Auto),
            "always" => Ok(SplitMode::Always),
            "never" => Ok(SplitMode::Never),
            other => Err(format!(
                "unknown --split {other:?}; use auto, always, or never"
            )),
        }
    }
}

/// Resolve whether this run should use helpers.
///
/// `fits_locally` is ignored unless `mode` is [`SplitMode::Auto`].
pub fn should_split(mode: SplitMode, fits_locally: bool) -> bool {
    match mode {
        SplitMode::Always => true,
        SplitMode::Never => false,
        SplitMode::Auto => !fits_locally,
    }
}

/// Helpers to wait for, given the split decision and the user's `--wait-for-helpers`.
///
/// If the caller left the historical default (`1`) and we decided not to split,
/// wait for zero helpers. An explicit wait is kept when splitting.
pub fn wait_helpers_for(split: bool, wait_for_helpers: usize, wait_explicit: bool) -> usize {
    if !split {
        if wait_explicit {
            wait_for_helpers
        } else {
            0
        }
    } else if wait_explicit {
        wait_for_helpers
    } else {
        wait_for_helpers.max(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_splits_only_when_model_does_not_fit() {
        assert!(!should_split(SplitMode::Auto, true));
        assert!(should_split(SplitMode::Auto, false));
        assert!(should_split(SplitMode::Always, true));
        assert!(!should_split(SplitMode::Never, false));
    }

    #[test]
    fn never_split_waits_for_zero_helpers_unless_explicit() {
        assert_eq!(wait_helpers_for(false, 1, false), 0);
        assert_eq!(wait_helpers_for(false, 2, true), 2);
        assert_eq!(wait_helpers_for(true, 1, false), 1);
    }

    #[test]
    fn parse_split_mode() {
        assert_eq!("AUTO".parse::<SplitMode>().unwrap(), SplitMode::Auto);
        assert!("maybe".parse::<SplitMode>().is_err());
    }
}
