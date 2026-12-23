// Import the alert builders - Purpose: Create alerts from findings
use crate::alert::{alert_create_from_finding, alert_group_by_root_cause};
// Import the blast radius - Purpose: Name the victims
use crate::blast_radius::blast_radius_compute;
// Import the shared types - Purpose: Decide verdicts
use crate::data_model::{GuardGraph, Level, Verdict};
// Import the score functions - Purpose: Summarize health
use crate::health_score::{health_score_for_graph, health_score_for_node};
// Import the digest function - Purpose: Seal the report
use crate::output_format::{output_format_compute_report_digest};
// Import the report types - Purpose: Build the report
use crate::report_model::{FeatureFinding, GuardAlert, GuardReport, ShadowDisagreement};
// Import the sorted map - Purpose: Group findings by feature
use std::collections::BTreeMap;

// Define a structure called ReportInputs - Purpose: Pass everything the report needs in one value
pub struct ReportInputs<'a> {
    // Declare the field report_kind - Purpose: Say which command made the report
    pub report_kind: &'a str,
    // Declare the field findings - Purpose: Hold the findings
    pub findings: Vec<FeatureFinding>,
    // Declare the field graph - Purpose: Supply blast radii when known
    pub graph: Option<&'a GuardGraph>,
    // Declare the field policy_digest - Purpose: Record the policy digest
    pub policy_digest: String,
    // Declare the field baseline_digest - Purpose: Record the baseline digest
    pub baseline_digest: String,
    // Declare the field candidate_digest - Purpose: Record the candidate digest
    pub candidate_digest: String,
    // Declare the field fail_on_warning - Purpose: Make a warn verdict fail the gate
    pub fail_on_warning: bool,
    // Declare the field shadow_disagreement - Purpose: Carry the information-only shares
    pub shadow_disagreement: Option<Vec<ShadowDisagreement>>,
}

// Define a function called guard_report_verdict with findings - Purpose: Derive the verdict from levels only, never from scores
pub fn guard_report_verdict(findings: &[FeatureFinding]) -> Verdict {
    // Return fail when any finding is fail or hash_mismatch - Purpose: Stop the release on an unwaived breach
    if findings.iter().any(|finding| matches!(finding.level, Level::Fail | Level::HashMismatch)) { return Verdict::Fail; }
    // Return warn when any finding is warn or insufficient_data - Purpose: Flag soft problems
    if findings.iter().any(|finding| matches!(finding.level, Level::Warn | Level::InsufficientData)) { return Verdict::Warn; }
    // Return pass - Purpose: Nothing blocks the release
    Verdict::Pass
}

// Define a function called guard_report_alerts with the report inputs - Purpose: Create, group and sort the alerts
fn guard_report_alerts(inputs: &ReportInputs) -> Vec<GuardAlert> {
    // Create an empty list called alerts - Purpose: Collect them
    let mut alerts: Vec<GuardAlert> = Vec::new();
    // Loop block: For each finding - Purpose: Raise its alerts
    for finding in &inputs.findings {
        // Create a list called blast of affected models, empty when no graph or feature is known - Purpose: Show who is hurt
        let blast = inputs.graph.and_then(|graph| blast_radius_compute(graph, &finding.feature_identifier).ok()).unwrap_or_default();
        // Add the alerts of this finding - Purpose: Collect them all
        alerts.extend(alert_create_from_finding(finding, &blast, &inputs.policy_digest));
    }
    // Group the alerts by root cause when a graph exists - Purpose: Avoid paging many times for one breach
    if let Some(graph) = inputs.graph { alerts = alert_group_by_root_cause(alerts, graph); }
    // Sort alerts by feature, metric and reason - Purpose: Keep output deterministic
    alerts.sort_by(|left, right| (&left.feature_identifier, &left.metric, &left.reason_code).cmp(&(&right.feature_identifier, &right.metric, &right.reason_code)));
    // Return the alerts - Purpose: Hand them to the caller
    alerts
}

// Define a function called guard_report_build with the report inputs - Purpose: Assemble, score and seal a guard_report
pub fn guard_report_build(mut inputs: ReportInputs) -> GuardReport {
    // Create an empty map called by_feature - Purpose: Group finding positions per feature
    let mut by_feature: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    // Record each finding position under its feature - Purpose: Score each node from its own findings
    for (position, finding) in inputs.findings.iter().enumerate() { by_feature.entry(finding.feature_identifier.clone()).or_default().push(position); }
    // Create an empty list called node_scores - Purpose: Feed the graph score
    let mut node_scores: Vec<(Option<u32>, usize)> = Vec::new();
    // Loop block: For each feature - Purpose: Compute its node score
    for (feature, positions) in &by_feature {
        // Create a list called group of its findings - Purpose: Score them together
        let group: Vec<&FeatureFinding> = positions.iter().map(|position| &inputs.findings[*position]).collect();
        // Create a variable called score - Purpose: Hold the node score
        let score = health_score_for_node(&group);
        // Create a number variable called weight of models downstream - Purpose: Weight widely used features more
        let weight = inputs.graph.and_then(|graph| blast_radius_compute(graph, feature).ok()).map_or(0, |models| models.len());
        // Add the pair - Purpose: Collect for the graph score
        node_scores.push((score, weight));
        // Store the score on each of its findings - Purpose: Show the score next to the evidence
        positions.iter().for_each(|position| inputs.findings[*position].node_health_score = score);
    }
    // Create a variable called verdict - Purpose: Decide the gate outcome
    let verdict = guard_report_verdict(&inputs.findings);
    // Create a number variable called exit_code - Purpose: Apply the gate rule
    let exit_code = if verdict == Verdict::Fail || (verdict == Verdict::Warn && inputs.fail_on_warning) { 1 } else { 0 };
    // Create the alerts - Purpose: Fill the report
    let alerts = guard_report_alerts(&inputs);
    // Create an optional number called minimum holding the lowest known score - Purpose: Show the worst node
    let minimum = node_scores.iter().filter_map(|(score, _)| *score).min();
    // Create the report without its digest - Purpose: Prepare the content to hash
    let mut report = GuardReport { schema_name: "guard_report".to_string(), schema_version: "1".to_string(), report_identifier: String::new(), report_kind: inputs.report_kind.to_string(), verdict, exit_code, graph_health_score: health_score_for_graph(&node_scores), minimum_node_health_score: minimum, findings: inputs.findings, alerts, policy_digest: inputs.policy_digest, baseline_digest: inputs.baseline_digest, candidate_digest: inputs.candidate_digest, report_digest: String::new(), tool_version: env!("CARGO_PKG_VERSION").to_string(), shadow_disagreement: inputs.shadow_disagreement, delivery_results: None };
    // Compute and store the digest - Purpose: Seal the content
    report.report_digest = output_format_compute_report_digest(&report);
    // Derive the identifier from the digest - Purpose: Keep identifiers deterministic
    report.report_identifier = format!("report-{}", &report.report_digest[..16]);
    // Return the report - Purpose: Hand it to the caller
    report
}
