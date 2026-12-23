// Import the downstream walk - Purpose: Group alerts by root cause
use crate::blast_radius::blast_radius_downstream;
// Import the shared types - Purpose: Build node pairs and severities
use crate::data_model::{data_model_node_identifier, GuardGraph, Level, Severity};
// Import the hasher - Purpose: Build deduplication keys
use crate::output_format::output_format_sha256_hex;
// Import the report types - Purpose: Build alerts
use crate::report_model::{BlastModel, FeatureFinding, GuardAlert, NodePair};
// Import the sorted set - Purpose: Keep grouping deterministic
use std::collections::BTreeSet;

// Define a function called alert_build with a finding, severity, reason, action, explanation, blast radius and policy digest - Purpose: Assemble one alert in one place
fn alert_build(finding: &FeatureFinding, severity: Severity, reason: &str, action: &str, explanation: String, blast: &[BlastModel], policy_digest: &str) -> GuardAlert {
    // Create a helper called stage_name that builds a node identifier or the word none - Purpose: Name both ends of the comparison
    let stage_name = |stage: Option<crate::data_model::Stage>| stage.map(|item| data_model_node_identifier(&finding.feature_identifier, item)).unwrap_or_else(|| "none".to_string());
    // Create a node pair from the two stages - Purpose: Say which nodes were compared
    let node_pair = NodePair { baseline_node_identifier: stage_name(finding.baseline_stage), candidate_node_identifier: stage_name(finding.candidate_stage) };
    // Create a text variable called key_text joining the pair, reason, metric and policy digest - Purpose: Make repeats recognizable
    let key_text = format!("{}|{}|{}|{}|{}", node_pair.baseline_node_identifier, node_pair.candidate_node_identifier, reason, finding.metric, policy_digest);
    // Create a text variable called deduplication_key hashing that text - Purpose: Give a short stable key
    let deduplication_key = output_format_sha256_hex(key_text.as_bytes());
    // Return the finished alert - Purpose: Hand it to the caller
    GuardAlert { alert_identifier: format!("alert-{}", &deduplication_key[..16]), deduplication_key, feature_identifier: finding.feature_identifier.clone(), node_pair, severity, reason_code: reason.to_string(), metric: finding.metric.clone(), observed_value: finding.observed_value, warn_threshold: finding.warn_threshold, fail_threshold: finding.fail_threshold, sample_count: finding.candidate_sample_count, explanation, owner: finding.owner.clone(), blast_radius: blast.to_vec(), recommended_action: action.to_string(), related_feature_identifiers: Vec::new() }
}

// Define a function called alert_create_from_finding with a finding, a blast radius and the policy digest - Purpose: Turn a finding into zero, one or two alerts
pub fn alert_create_from_finding(finding: &FeatureFinding, blast: &[BlastModel], policy_digest: &str) -> Vec<GuardAlert> {
    // Create an empty list called alerts - Purpose: Collect the alerts
    let mut alerts = Vec::new();
    // Conditional block: Choose severity and action by level and reason - Purpose: Follow the Pseudocode rules
    let (severity, action) = match (finding.level, finding.reason_code.as_str()) {
        // If the level is ok then raise nothing - Purpose: Stay quiet when all is well
        (Level::Ok, _) => return alerts,
        // If a hash mismatch then critical and halt_promotion - Purpose: Stop changed transforms
        (Level::HashMismatch, _) => (Severity::Critical, "halt_promotion"),
        // If fail then critical and page_owner - Purpose: Call the owner
        (Level::Fail, _) => (Severity::Critical, "page_owner"),
        // If a suspected seasonal shift then warn and compare_rolling_baseline - Purpose: Ask for a second look instead of a page
        (_, "seasonal_shift_suspected") => (Severity::Warn, "compare_rolling_baseline"),
        // If insufficient data then warn and collect_more_samples - Purpose: Ask for more evidence
        (Level::InsufficientData, _) => (Severity::Warn, "collect_more_samples"),
        // If waived then info and no_action - Purpose: Record the use of the waiver
        (Level::Waived, _) => (Severity::Info, "no_action"),
        // If warn then warn and review_before_promotion - Purpose: Ask for review
        (Level::Warn, _) => (Severity::Warn, "review_before_promotion"),
    };
    // Add the main alert - Purpose: Report the finding
    alerts.push(alert_build(finding, severity, &finding.reason_code, action, finding.explanation.clone(), blast, policy_digest));
    // Conditional block: If the waiver for this breach has ended then perform the following actions - Purpose: Raise the extra waiver_expired alert
    if finding.waiver_expired {
        // Add the waiver_expired alert - Purpose: Make the lapse visible
        alerts.push(alert_build(finding, Severity::Warn, "waiver_expired", "renew_or_remove_waiver", format!("{} A waiver for this feature and metric has expired, so renew or remove it.", finding.explanation), blast, policy_digest));
    }
    // Return the alerts - Purpose: Hand them to the caller
    alerts
}

// Define a function called alert_group_by_root_cause with alerts and a graph - Purpose: Keep one alert per root-cause feature so one breach pages once
pub fn alert_group_by_root_cause(alerts: Vec<GuardAlert>, graph: &GuardGraph) -> Vec<GuardAlert> {
    // Create a helper called breached - Purpose: Group only real breaches
    let breached = |alert: &GuardAlert| alert.reason_code == "threshold_breach" || alert.reason_code == "transform_hash_mismatch";
    // Create a set called features of breached features - Purpose: Know which features can be roots
    let features: BTreeSet<String> = alerts.iter().filter(|alert| breached(alert)).map(|alert| alert.feature_identifier.clone()).collect();
    // Create a helper called root_of that finds the most upstream breached feature feeding a feature, or the feature itself - Purpose: Pick the root cause
    let root_of = |feature: &str| -> String { features.iter().find(|other| other.as_str() != feature && blast_radius_downstream(graph, other).contains_key(feature) && !features.iter().any(|upper| upper != *other && blast_radius_downstream(graph, upper).contains_key(other.as_str()))).cloned().unwrap_or_else(|| feature.to_string()) };
    // Create an empty list called kept - Purpose: Hold the head alerts
    let mut kept: Vec<GuardAlert> = Vec::new();
    // Create an empty list called folded of root and child pairs - Purpose: Remember what was merged
    let mut folded: Vec<(String, String)> = Vec::new();
    // Loop block: For each alert - Purpose: Keep it or fold it into its root
    for alert in alerts {
        // Create a text variable called root - Purpose: Find where it belongs
        let root = if breached(&alert) { root_of(&alert.feature_identifier) } else { alert.feature_identifier.clone() };
        // Keep root alerts and fold the rest - Purpose: Page once per root cause
        if root == alert.feature_identifier { kept.push(alert); } else { folded.push((root, alert.feature_identifier.clone())); }
    }
    // Loop block: For each kept alert - Purpose: List the features folded into it
    for alert in kept.iter_mut() {
        // Create a list called related of folded child features - Purpose: Show the downstream breaches
        let mut related: Vec<String> = folded.iter().filter(|(root, _)| *root == alert.feature_identifier).map(|(_, child)| child.clone()).collect();
        // Sort the list - Purpose: Keep output deterministic
        related.sort();
        // Remove repeats - Purpose: Name each feature once
        related.dedup();
        // Store the list on the alert - Purpose: Show the grouping
        alert.related_feature_identifiers = related;
    }
    // Return the kept alerts - Purpose: Hand them to the caller
    kept
}
