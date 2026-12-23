// Import the error helpers - Purpose: Report invalid waivers
use crate::error_model::{error_model_new, ErrorKind, GuardError, GuardResult};
// Import the policy types - Purpose: Read waivers
use crate::policy_model::{PolicyFile, Waiver};
// Import the time parser - Purpose: Compare expiry instants
use crate::time_stamp::time_stamp_parse;

// Derive debug and comparison for the status - Purpose: Test statuses directly
#[derive(Debug, Clone, PartialEq)]
// Define a list of waiver states - Purpose: Name what a waiver can be
pub enum WaiverStatus {
    // Add Active - Purpose: Still covers its breach
    Active,
    // Add Expired - Purpose: Past its expires_at moment
    Expired,
    // Add TooLong - Purpose: Lives longer than the policy allows
    TooLong,
    // Add Invalid with a reason - Purpose: Missing owner or expiry
    Invalid(String),
}

// Derive debug and comparison for the lookup result - Purpose: Test lookups directly
#[derive(Debug, Clone, PartialEq)]
// Define a list of lookup outcomes - Purpose: Tell the gate what it found
pub enum WaiverLookup {
    // Add NoneFound - Purpose: No waiver covers the breach
    NoneFound,
    // Add Active with the waiver identifier - Purpose: Cover the breach
    Active(String),
    // Add Expired with the waiver identifier - Purpose: Report that cover has ended
    Expired(String),
}

// Define a function called waiver_status with a waiver, the maximum life and the current time - Purpose: Judge one waiver
pub fn waiver_status(waiver: &Waiver, maximum_waiver_days: u64, current_time: i64) -> WaiverStatus {
    // Conditional block: If the owner is missing then perform the following actions - Purpose: Enforce that someone accepts the risk
    if waiver.owner.trim().is_empty() {
        // Return Invalid with the reason - Purpose: Name the problem
        return WaiverStatus::Invalid("the waiver has no owner".to_string());
    }
    // Conditional block: Read the expiry instant - Purpose: Require a valid expiry
    let expires = match waiver.expires_at.as_deref().map(time_stamp_parse) {
        // If it parses then use the seconds - Purpose: Compare with the clock argument
        Some(Some(seconds)) => seconds,
        // If it does not parse then return Invalid - Purpose: Refuse unreadable expiry
        Some(None) => return WaiverStatus::Invalid("expires_at is not a valid UTC instant".to_string()),
        // If it is absent then return Invalid - Purpose: Enforce an expiry date
        None => return WaiverStatus::Invalid("the waiver has no expires_at".to_string()),
    };
    // Create an optional number called created from created_at - Purpose: Allow the maximum-life check
    let created = waiver.created_at.as_deref().and_then(time_stamp_parse);
    // Conditional block: If the waiver lives longer than the maximum then perform the following actions - Purpose: Enforce the cap on waiver life
    if created.is_some_and(|start| expires - start > maximum_waiver_days as i64 * 86400) {
        // Return TooLong - Purpose: Treat it as not covering anything
        return WaiverStatus::TooLong;
    }
    // Conditional block: If expiry is at or before the current time then perform the following actions - Purpose: Count an exact-moment expiry as expired
    if expires <= current_time {
        // Return Expired - Purpose: Let the breach return to its true level
        return WaiverStatus::Expired;
    }
    // Return Active - Purpose: Let the waiver cover its breach
    WaiverStatus::Active
}

// Define a function called waiver_problem with a waiver and its status - Purpose: Turn a bad status into a waiver_invalid error
pub fn waiver_problem(waiver: &Waiver, status: &WaiverStatus) -> Option<GuardError> {
    // Conditional block: Choose the wording by status - Purpose: Say plainly what is wrong
    let message = match status {
        // If invalid then quote the reason - Purpose: Name the waiver and the fault
        WaiverStatus::Invalid(reason) => format!("Waiver {}: {}", waiver.waiver_identifier, reason),
        // If too long then say so - Purpose: Name the waiver and the fault
        WaiverStatus::TooLong => format!("Waiver {} lives longer than maximum_waiver_days", waiver.waiver_identifier),
        // Otherwise there is no problem - Purpose: Report only real faults
        _ => return None,
    };
    // Return a waiver_invalid error - Purpose: Give the validator its problem
    Some(error_model_new(ErrorKind::WaiverInvalid, &message, &format!("waivers/{}", waiver.waiver_identifier), "Name an owner, set expires_at, and keep the life within maximum_waiver_days"))
}

// Define a function called waiver_find_active with a policy, a feature, a metric name and the current time - Purpose: Find the waiver, if any, that covers one breach
pub fn waiver_find_active(policy: &PolicyFile, feature_identifier: &str, metric_name: &str, current_time: i64) -> GuardResult<WaiverLookup> {
    // Create an optional text variable called expired - Purpose: Remember an ended waiver in case no active one exists
    let mut expired: Option<String> = None;
    // Loop block: For each waiver in file order - Purpose: Test every waiver
    for waiver in &policy.waivers {
        // Conditional block: If the waiver covers another feature or metric then perform the following actions - Purpose: Waivers never cover more than one feature and one metric
        if waiver.feature_identifier != feature_identifier || waiver.metric != metric_name {
            // Skip to the next waiver - Purpose: Ignore unrelated waivers
            continue;
        }
        // Create a variable called status judging this waiver - Purpose: Decide whether it counts
        let status = waiver_status(waiver, policy.maximum_waiver_days, current_time);
        // Conditional block: If the status is a fault then perform the following actions - Purpose: Refuse faulty waivers
        if let Some(problem) = waiver_problem(waiver, &status) {
            // Conditional block: If the fault is not merely a long life then perform the following actions - Purpose: Treat a long life as expired and everything else as an error
            if status != WaiverStatus::TooLong {
                // Return the waiver_invalid error - Purpose: Stop on a waiver with no owner or expiry
                return Err(problem);
            }
        }
        // Conditional block: If the waiver is active then perform the following actions - Purpose: Prefer a live waiver
        if status == WaiverStatus::Active {
            // Return Active with its identifier - Purpose: Cover the breach
            return Ok(WaiverLookup::Active(waiver.waiver_identifier.clone()));
        }
        // Remember this waiver as the expired one - Purpose: Report its end if nothing else covers
        expired = Some(waiver.waiver_identifier.clone());
    }
    // Return Expired when one was remembered and NoneFound otherwise - Purpose: Finish the lookup
    Ok(expired.map_or(WaiverLookup::NoneFound, WaiverLookup::Expired))
}
