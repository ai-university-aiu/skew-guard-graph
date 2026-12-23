// Import the shared enums - Purpose: Type the policy fields
use crate::data_model::{BaselineMode, HashRule, PolicyMetric, Severity};
// Import the serialization traits - Purpose: Read and write policy files as JSON
use serde::{Deserialize, Serialize};

// Define a function called policy_model_default_window_count - Purpose: Supply the default rolling window count
fn policy_model_default_window_count() -> u64 {
    // Return three - Purpose: Use three earlier windows when the policy is silent
    3
}

// Define a function called policy_model_default_hash_rule - Purpose: Supply the default hash rule
fn policy_model_default_hash_rule() -> HashRule {
    // Return require_equal - Purpose: Catch changed transforms unless a policy opts out
    HashRule::RequireEqual
}

// Define a function called policy_model_default_baseline_mode - Purpose: Supply the default baseline mode
fn policy_model_default_baseline_mode() -> BaselineMode {
    // Return fixed_training - Purpose: Compare with the training baseline unless told otherwise
    BaselineMode::FixedTraining
}

// Define a function called policy_model_default_waiver_days - Purpose: Supply the default maximum waiver life
fn policy_model_default_waiver_days() -> u64 {
    // Return ninety - Purpose: Match the Specification default
    90
}

// Derive cloning, comparison and serialization for the threshold policy - Purpose: Copy and compare policies in tests
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
// Define a structure called ThresholdPolicy - Purpose: Hold the limits for one metric on matching features
pub struct ThresholdPolicy {
    // Declare the field policy_identifier - Purpose: Name the policy
    pub policy_identifier: String,
    // Declare the field feature_pattern - Purpose: Say which features it covers
    pub feature_pattern: String,
    // Declare the field metric - Purpose: Say which metric it limits
    pub metric: PolicyMetric,
    // Declare the field warn_threshold - Purpose: Set the warn limit
    pub warn_threshold: f64,
    // Declare the field fail_threshold - Purpose: Set the fail limit
    pub fail_threshold: f64,
    // Declare the field min_sample_size - Purpose: Set the least samples each side needs
    #[serde(default)] pub min_sample_size: u64,
    // Declare the field baseline_mode - Purpose: Choose the baseline
    #[serde(default = "policy_model_default_baseline_mode")] pub baseline_mode: BaselineMode,
    // Declare the field rolling_window_count - Purpose: Say how many earlier windows form the rolling baseline
    #[serde(default = "policy_model_default_window_count")] pub rolling_window_count: u64,
    // Declare the field hash_rule - Purpose: Choose how hashes are judged
    #[serde(default = "policy_model_default_hash_rule")] pub hash_rule: HashRule,
}

// Derive default, cloning, comparison and serialization for the defaults - Purpose: Let a policy file omit its defaults
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
// Define a structure called PolicyDefaults - Purpose: Hold one default policy per metric
pub struct PolicyDefaults {
    // Declare the optional field psi - Purpose: Default for psi
    #[serde(default, skip_serializing_if = "Option::is_none")] pub psi: Option<ThresholdPolicy>,
    // Declare the optional field l_inf - Purpose: Default for l_inf
    #[serde(default, skip_serializing_if = "Option::is_none")] pub l_inf: Option<ThresholdPolicy>,
    // Declare the optional field kl_div - Purpose: Default for kl_div
    #[serde(default, skip_serializing_if = "Option::is_none")] pub kl_div: Option<ThresholdPolicy>,
    // Declare the optional field null_rate - Purpose: Default for null_rate
    #[serde(default, skip_serializing_if = "Option::is_none")] pub null_rate: Option<ThresholdPolicy>,
    // Declare the optional field unmatched_feature_level - Purpose: Say how to treat features with no policy
    #[serde(default, skip_serializing_if = "Option::is_none")] pub unmatched_feature_level: Option<String>,
}

// Derive cloning, comparison and serialization for the waiver - Purpose: Copy and compare waivers in tests
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
// Define a structure called Waiver - Purpose: Hold one time-limited permission to accept a breach
pub struct Waiver {
    // Declare the field waiver_identifier - Purpose: Name the waiver
    pub waiver_identifier: String,
    // Declare the field feature_identifier - Purpose: Name the one feature it covers
    pub feature_identifier: String,
    // Declare the field metric - Purpose: Name the one metric it covers
    pub metric: String,
    // Declare the field reason - Purpose: Explain why the risk is accepted
    #[serde(default)] pub reason: String,
    // Declare the field owner - Purpose: Name who accepts the risk
    #[serde(default)] pub owner: String,
    // Declare the optional field created_at - Purpose: Allow the maximum-life check
    #[serde(default, skip_serializing_if = "Option::is_none")] pub created_at: Option<String>,
    // Declare the optional field expires_at - Purpose: Say when the waiver ends
    #[serde(default, skip_serializing_if = "Option::is_none")] pub expires_at: Option<String>,
}

// Derive cloning, comparison and serialization for the alert route - Purpose: Copy and compare routes in tests
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
// Define a structure called AlertRoute - Purpose: Hold one place alerts are sent
pub struct AlertRoute {
    // Declare the field route_identifier - Purpose: Name the route
    pub route_identifier: String,
    // Declare the field channel - Purpose: Say slack, pagerduty, github_checks or webhook
    pub channel: String,
    // Declare the field minimum_severity - Purpose: Filter out quieter alerts
    pub minimum_severity: Severity,
    // Declare the optional field owner_filter - Purpose: Restrict the route to one owner
    #[serde(default, skip_serializing_if = "Option::is_none")] pub owner_filter: Option<String>,
    // Declare the field cooldown_seconds - Purpose: Set the quiet time before a repeat
    #[serde(default)] pub cooldown_seconds: u64,
    // Declare the field destination_reference - Purpose: Point at the secret that holds the destination
    pub destination_reference: String,
}

// Derive cloning, comparison and serialization for the policy file - Purpose: Copy and compare policy files in tests
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
// Define a structure called PolicyFile - Purpose: Hold the whole reviewed policy
pub struct PolicyFile {
    // Declare the field schema_name - Purpose: Name the schema
    pub schema_name: String,
    // Declare the field schema_version - Purpose: Name the schema version
    pub schema_version: String,
    // Declare the field policies - Purpose: List the matching policies
    #[serde(default)] pub policies: Vec<ThresholdPolicy>,
    // Declare the field defaults - Purpose: Hold the fallback policies
    #[serde(default)] pub defaults: PolicyDefaults,
    // Declare the field waivers - Purpose: List the waivers
    #[serde(default)] pub waivers: Vec<Waiver>,
    // Declare the field alert_routes - Purpose: List the alert routes
    #[serde(default)] pub alert_routes: Vec<AlertRoute>,
    // Declare the field maximum_waiver_days - Purpose: Cap the life of a waiver
    #[serde(default = "policy_model_default_waiver_days")] pub maximum_waiver_days: u64,
    // Declare the field allowed_destination_hosts - Purpose: Optionally restrict where alerts may be sent
    #[serde(default)] pub allowed_destination_hosts: Vec<String>,
}
