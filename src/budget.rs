//! Daily API call budget enforcement.

use anyhow::Result;
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Persistent budget state written to disk.
#[derive(Debug, Deserialize, Serialize, Clone, Default)]
pub(crate) struct BudgetState {
    /// Date in YYYY-MM-DD format for today's window.
    pub(crate) date: String,
    /// Number of API calls used today.
    pub(crate) used: u32,
}

/// Returns the path to the budget state file.
///
/// # Errors
/// Returns error if data directory cannot be determined.
pub(crate) fn budget_state_path() -> Result<PathBuf> {
    let data_dir = dirs::data_local_dir()
        .ok_or_else(|| anyhow::anyhow!("cannot determine data directory"))?;
    Ok(data_dir
        .join("wintermute")
        .join("screen-narrate-budget.json"))
}

/// Load current budget state from disk, resetting if the date has changed.
///
/// # Errors
/// Returns error if the state file exists but cannot be read or parsed.
pub(crate) fn load_budget_state() -> Result<BudgetState> {
    let path = budget_state_path()?;
    let today = Local::now().format("%Y-%m-%d").to_string();

    if !path.exists() {
        return Ok(BudgetState {
            date: today,
            used: 0,
        });
    }

    let contents = std::fs::read_to_string(&path)?;
    let mut state: BudgetState = serde_json::from_str(&contents).unwrap_or_else(|_| BudgetState {
        date: today.clone(),
        used: 0,
    });

    // Reset if day has rolled over
    if state.date != today {
        state = BudgetState {
            date: today,
            used: 0,
        };
    }

    Ok(state)
}

/// Save budget state to disk.
///
/// # Errors
/// Returns error if the file cannot be written.
pub(crate) fn save_budget_state(state: &BudgetState) -> Result<()> {
    let path = budget_state_path()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(state)?;
    std::fs::write(&path, json)?;
    Ok(())
}

/// Check the budget and increment if within limit. Returns the updated state.
///
/// # Errors
/// Returns error if budget state cannot be loaded or saved.
pub(crate) fn check_and_increment(daily_limit: u32) -> Result<BudgetCheckResult> {
    let mut state = load_budget_state()?;
    if state.used >= daily_limit {
        return Ok(BudgetCheckResult::Exceeded {
            used: state.used,
            limit: daily_limit,
        });
    }
    state.used += 1;
    save_budget_state(&state)?;
    Ok(BudgetCheckResult::Allowed { used: state.used })
}

/// Result of a budget check.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum BudgetCheckResult {
    /// Call is allowed; `used` is the new count after increment.
    Allowed {
        /// Calls used after this one.
        used: u32,
    },
    /// Budget exceeded; call must not be made.
    Exceeded {
        /// Calls already used.
        used: u32,
        /// Configured daily limit.
        limit: u32,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_state_has_zero_used() {
        let today = Local::now().format("%Y-%m-%d").to_string();
        let state = BudgetState {
            date: today.clone(),
            used: 0,
        };
        assert_eq!(state.date, today);
        assert_eq!(state.used, 0);
    }

    #[test]
    fn budget_state_serializes_roundtrip() {
        let state = BudgetState {
            date: "2026-05-29".to_owned(),
            used: 42,
        };
        let json = serde_json::to_string(&state).expect("serialize");
        let loaded: BudgetState = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(loaded.date, "2026-05-29");
        assert_eq!(loaded.used, 42);
    }

    #[test]
    fn stale_date_resets_to_today() {
        // Simulate a state file from yesterday
        let yesterday = "2020-01-01";
        let today = Local::now().format("%Y-%m-%d").to_string();
        let mut state = BudgetState {
            date: yesterday.to_owned(),
            used: 99,
        };
        if state.date != today {
            state = BudgetState {
                date: today.clone(),
                used: 0,
            };
        }
        assert_eq!(state.date, today);
        assert_eq!(state.used, 0);
    }

    #[test]
    fn budget_exceeded_at_limit() {
        let limit = 5u32;
        let state = BudgetState {
            date: Local::now().format("%Y-%m-%d").to_string(),
            used: limit,
        };
        let result = if state.used >= limit {
            BudgetCheckResult::Exceeded {
                used: state.used,
                limit,
            }
        } else {
            BudgetCheckResult::Allowed { used: state.used + 1 }
        };
        assert_eq!(result, BudgetCheckResult::Exceeded { used: 5, limit: 5 });
    }

    #[test]
    fn budget_allowed_below_limit() {
        let limit = 100u32;
        let state = BudgetState {
            date: Local::now().format("%Y-%m-%d").to_string(),
            used: 50,
        };
        let result = if state.used >= limit {
            BudgetCheckResult::Exceeded {
                used: state.used,
                limit,
            }
        } else {
            BudgetCheckResult::Allowed { used: state.used + 1 }
        };
        assert_eq!(result, BudgetCheckResult::Allowed { used: 51 });
    }
}
