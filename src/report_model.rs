// Import the shared enums - Purpose: Type the report fields
use crate::data_model::{Level, Severity, Stage, Verdict};
// Import the serialization traits - Purpose: Read and write reports as JSON
use serde::{Deserialize, Serialize};

// Derive cloning, comparison and serialization for the blast model - Purpose: Copy and compare affected models in tests
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
// Define a structure called BlastModel - Purpose: Hold one model harmed by a breached feature
pub struct BlastModel {
    // Declare the field model_identifier - Purpose: Name the model
    pub model_identifier: String,
    // Declare the field owner - Purpose: Name who owns it
    pub owner: String,
    // Declare the field criticality - Purpose: Say how critical it is
    pub criticality: String,
    // Declare the field hop_distance - Purpose: Say how many links separate it from the feature
    pub hop_distance: u32,
}

// Derive cloning, comparison and serialization for the node pair - Purpose: Copy and compare pairs in tests
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
// Define a structure called NodePair - Purpose: Hold the two nodes an alert compares
pub struct NodePair {
    // Declare the field baseline_node_identifier - Purpose: Name the baseline node
    pub baseline_node_identifier: String,
    // Declare the field candidate_node_identifier - Purpose: Name the candidate node
    pub candidate_node_identifier: String,
}

// Derive cloning, comparison and serialization for the alert - Purpose: Copy and compare alerts in tests
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
// Define a structure called GuardAlert - Purpose: Hold one alert for a person or a pager
pub struct GuardAlert {
    // Declare the field alert_identifier - Purpose: Name the alert
    pub alert_identifier: String,
    // Declare the field deduplication_key - Purpose: Let repeats be recognized
    pub deduplication_key: String,
    // Declare the field feature_identifier - Purpose: Name the feature at fault
    pub feature_identifier: String,
    // Declare the field node_pair - Purpose: Name the two nodes compared
    pub node_pair: NodePair,
    // Declare the field severity - Purpose: Say how serious it is
    pub severity: Severity,
    // Declare the field reason_code - Purpose: Say why it was raised
    pub reason_code: String,
    // Declare the field metric - Purpose: Name the metric
    pub metric: String,
    // Declare the field observed_value - Purpose: Give the measured number
    pub observed_value: f64,
    // Declare the field warn_threshold - Purpose: Give the warn limit
    pub warn_threshold: f64,
    // Declare the field fail_threshold - Purpose: Give the fail limit
    pub fail_threshold: f64,
    // Declare the field sample_count - Purpose: Give the candidate sample count
    pub sample_count: u64,
    // Declare the field explanation - Purpose: Say it in plain words
    pub explanation: String,
    // Declare the field owner - Purpose: Name who to call
    pub owner: String,
    // Declare the field blast_radius - Purpose: List the models harmed
    pub blast_radius: Vec<BlastModel>,
    // Declare the field recommended_action - Purpose: Say what to do next
    pub recommended_action: String,
    // Declare the optional list related_feature_identifiers - Purpose: List downstream features folded into this alert
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub related_feature_identifiers: Vec<String>,
}

// Derive cloning, comparison and serialization for the finding - Purpose: Copy and compare findings in tests
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
// Define a structure called FeatureFinding - Purpose: Hold the result for one feature and one metric
pub struct FeatureFinding {
    // Declare the field feature_identifier - Purpose: Name the feature
    pub feature_identifier: String,
    // Declare the field baseline_stage - Purpose: Say which stage was the baseline
    pub baseline_stage: Option<Stage>,
    // Declare the field candidate_stage - Purpose: Say which stage was the candidate
    pub candidate_stage: Option<Stage>,
    // Declare the field metric - Purpose: Name the metric or transform_hash
    pub metric: String,
    // Declare the field observed_value - Purpose: Give the measured number
    pub observed_value: f64,
    // Declare the field warn_threshold - Purpose: Give the warn limit
    pub warn_threshold: f64,
    // Declare the field fail_threshold - Purpose: Give the fail limit
    pub fail_threshold: f64,
    // Declare the field baseline_sample_count - Purpose: Count baseline samples
    pub baseline_sample_count: u64,
    // Declare the field candidate_sample_count - Purpose: Count candidate samples
    pub candidate_sample_count: u64,
    // Declare the field node_health_score - Purpose: Hold the node score or nothing when unknown
    pub node_health_score: Option<u32>,
    // Declare the field explanation - Purpose: Say it in plain words
    pub explanation: String,
    // Declare the field level - Purpose: Say how serious it is
    pub level: Level,
    // Declare the field reason_code - Purpose: Say why it was raised
    pub reason_code: String,
    // Declare the optional field waiver_identifier - Purpose: Show the waiver that covered the breach
    #[serde(default, skip_serializing_if = "Option::is_none")] pub waiver_identifier: Option<String>,
    // Declare the field waiver_expired - Purpose: Mark a breach whose waiver has ended
    #[serde(default, skip_serializing_if = "std::ops::Not::not")] pub waiver_expired: bool,
    // Declare the field modality - Purpose: Group shadow findings by modality
    pub modality: String,
    // Declare the field owner - Purpose: Name who answers for the feature
    pub owner: String,
}

// Derive cloning, comparison and serialization for the delivery result - Purpose: Copy and compare results in tests
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
// Define a structure called DeliveryResult - Purpose: Hold the outcome of one alert on one route
pub struct DeliveryResult {
    // Declare the field alert_identifier - Purpose: Name the alert
    pub alert_identifier: String,
    // Declare the field route_identifier - Purpose: Name the route
    pub route_identifier: String,
    // Declare the field channel - Purpose: Name the channel
    pub channel: String,
    // Declare the field status - Purpose: Say sent, failed, skipped_duplicate or dry_run
    pub status: String,
    // Declare the field attempts - Purpose: Count the tries made
    pub attempts: u32,
    // Declare the field message - Purpose: Explain the outcome without any secret
    pub message: String,
    // Declare the optional field payload - Purpose: Show the payload on a dry run
    #[serde(default, skip_serializing_if = "Option::is_none")] pub payload: Option<serde_json::Value>,
}

// Derive cloning, comparison and serialization for the disagreement - Purpose: Copy and compare shares in tests
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
// Define a structure called ShadowDisagreement - Purpose: Hold the information-only share of disagreeing pairs
pub struct ShadowDisagreement {
    // Declare the field feature_identifier - Purpose: Name the feature
    pub feature_identifier: String,
    // Declare the field modality - Purpose: Name the modality
    pub modality: String,
    // Declare the field pair_count - Purpose: Count the pairs
    pub pair_count: u64,
    // Declare the field disagreement_share - Purpose: Give the share that disagree
    pub disagreement_share: f64,
}

// Derive cloning, comparison and serialization for the report - Purpose: Copy and compare reports in tests
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
// Define a structure called GuardReport - Purpose: Hold one whole gate result
pub struct GuardReport {
    // Declare the field schema_name - Purpose: Name the schema
    pub schema_name: String,
    // Declare the field schema_version - Purpose: Name the schema version
    pub schema_version: String,
    // Declare the field report_identifier - Purpose: Name the report
    pub report_identifier: String,
    // Declare the field report_kind - Purpose: Say pre_promotion, shadow_diff, runtime_evaluation or simulation
    pub report_kind: String,
    // Declare the field verdict - Purpose: State pass, warn or fail
    pub verdict: Verdict,
    // Declare the field exit_code - Purpose: Record the gate exit code
    pub exit_code: i32,
    // Declare the field graph_health_score - Purpose: Summarize the graph
    pub graph_health_score: Option<f64>,
    // Declare the field minimum_node_health_score - Purpose: Show the worst node
    pub minimum_node_health_score: Option<u32>,
    // Declare the field findings - Purpose: List every finding
    pub findings: Vec<FeatureFinding>,
    // Declare the field alerts - Purpose: List every alert
    pub alerts: Vec<GuardAlert>,
    // Declare the field policy_digest - Purpose: Identify the policy bytes
    pub policy_digest: String,
    // Declare the field baseline_digest - Purpose: Identify the baseline bytes
    pub baseline_digest: String,
    // Declare the field candidate_digest - Purpose: Identify the candidate bytes
    pub candidate_digest: String,
    // Declare the field report_digest - Purpose: Identify the report content
    pub report_digest: String,
    // Declare the field tool_version - Purpose: Record the program version
    pub tool_version: String,
    // Declare the optional field shadow_disagreement - Purpose: Show information-only disagreement shares
    #[serde(default, skip_serializing_if = "Option::is_none")] pub shadow_disagreement: Option<Vec<ShadowDisagreement>>,
    // Declare the optional field delivery_results - Purpose: Show alert delivery outcomes
    #[serde(default, skip_serializing_if = "Option::is_none")] pub delivery_results: Option<Vec<DeliveryResult>>,
}

// Derive cloning, comparison and serialization for the observation - Purpose: Copy and compare observations in tests
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
// Define a structure called ShadowObservation - Purpose: Hold one mirrored request pair
pub struct ShadowObservation {
    // Declare the field request_identifier - Purpose: Name the request
    pub request_identifier: String,
    // Declare the field feature_identifier - Purpose: Name the feature
    pub feature_identifier: String,
    // Declare the field modality - Purpose: Name the modality
    pub modality: String,
    // Declare the field production_value - Purpose: Hold the production value
    pub production_value: serde_json::Value,
    // Declare the field candidate_value - Purpose: Hold the candidate value
    pub candidate_value: serde_json::Value,
    // Declare the field observed_at - Purpose: Record when it was seen
    #[serde(default)] pub observed_at: String,
}

// Derive cloning, comparison and serialization for the batch - Purpose: Copy and compare batches in tests
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
// Define a structure called ShadowBatch - Purpose: Hold a batch of mirrored pairs
pub struct ShadowBatch {
    // Declare the field schema_name - Purpose: Name the schema
    pub schema_name: String,
    // Declare the field schema_version - Purpose: Name the schema version
    pub schema_version: String,
    // Declare the field batch_identifier - Purpose: Name the batch
    pub batch_identifier: String,
    // Declare the field candidate_identifier - Purpose: Name the candidate pipeline
    pub candidate_identifier: String,
    // Declare the field observations - Purpose: List the pairs
    pub observations: Vec<ShadowObservation>,
}
