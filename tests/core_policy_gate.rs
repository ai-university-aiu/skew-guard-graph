// Import the shared types - Purpose: Build nodes in tests
use skew_guard_graph::data_model::{GuardNode, Level, Severity, SketchKind, Stage};
// Import the sketch and metric types - Purpose: Build policies and sketches
use skew_guard_graph::data_model::{DistributionSketch, PolicyMetric};
// Import the error kinds - Purpose: Check refusals
use skew_guard_graph::error_model::ErrorKind;
// Import the scores - Purpose: Test the formula
use skew_guard_graph::health_score::{health_score_for_graph, health_score_for_node};
// Import the policy functions - Purpose: Test them
use skew_guard_graph::policy::{policy_find_matching, policy_pattern_matches, policy_validate};
// Import the policy type - Purpose: Build policies from JSON
use skew_guard_graph::policy_model::PolicyFile;
// Import the gate - Purpose: Test it
use skew_guard_graph::pre_promotion_gate::{pre_promotion_gate_classify_value, pre_promotion_gate_evaluate_sets};
// Import the low-volume rule - Purpose: Test it
use skew_guard_graph::sample_guard::sample_guard_is_sufficient;
// Import the waiver lookup - Purpose: Test it
use skew_guard_graph::waiver::{waiver_find_active, WaiverLookup};
// Import the sorted map - Purpose: Pass an empty rolling map
use std::collections::BTreeMap;

// Define a helper called policy_from that parses policy JSON - Purpose: Write short policies in tests
fn policy_from(text: &str) -> PolicyFile { serde_json::from_str(text).unwrap() }

// Define a function called node with a feature, stage, counts and a hash - Purpose: Build a node quickly
fn node(feature: &str, stage: Stage, counts: Vec<u64>, hash: Option<&str>) -> GuardNode {
    // Create a number variable called total - Purpose: Fill total_count
    let total: u64 = counts.iter().sum();
    // Create the sketch - Purpose: Hold the statistics
    let sketch = DistributionSketch { sketch_kind: SketchKind::NumericHistogram, bin_edges: (0..=counts.len()).map(|index| index as f64).collect(), bin_counts: counts, category_labels: vec![], category_counts: vec![], quantile_levels: vec![], quantile_values: vec![], distinct_precision: None, distinct_registers: None, null_count: 0, total_count: total, minimum: None, maximum: None };
    // Return the node - Purpose: Hand it to the test
    GuardNode { node_identifier: format!("{}@x", feature), feature_identifier: feature.to_string(), stage, distribution_sketch: sketch, sample_count: total, transform_hash: hash.map(|text| text.to_string()), modality: "tabular".to_string(), owner: "team".to_string(), window_start: None, window_end: None, slice_identifier: None, health_score: None }
}

// Define a constant policy text with an exact, a prefix and a suffix policy - Purpose: Share it between tests
const BASE_POLICY: &str = r#"{"schema_name":"policy_file","schema_version":"1","policies":[{"policy_identifier":"exact","feature_pattern":"income","metric":"psi","warn_threshold":0.1,"fail_threshold":0.25,"min_sample_size":10},{"policy_identifier":"star","feature_pattern":"inc*","metric":"psi","warn_threshold":0.2,"fail_threshold":0.5},{"policy_identifier":"suffix","feature_pattern":"*_bucket","metric":"psi","warn_threshold":0.3,"fail_threshold":0.6}],"defaults":{"unmatched_feature_level":"warn"}}"#;

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check matching order
fn policy_matching_prefers_exact_then_longer_patterns() {
    // Create the policy - Purpose: Test it
    let policy = policy_from(BASE_POLICY);
    // Check that the exact name wins over the star pattern - Purpose: Match the Specification
    assert_eq!(policy_find_matching(&policy, "income", PolicyMetric::Psi).unwrap().unwrap().policy_identifier, "exact");
    // Check that the prefix pattern applies - Purpose: Match the Specification
    assert_eq!(policy_find_matching(&policy, "income_x", PolicyMetric::Psi).unwrap().unwrap().policy_identifier, "star");
    // Check that the suffix pattern applies - Purpose: Match the Specification
    assert_eq!(policy_find_matching(&policy, "age_bucket", PolicyMetric::Psi).unwrap().unwrap().policy_identifier, "suffix");
    // Check that an unmatched feature has no policy and no default - Purpose: Leave it to unmatched_feature_level
    assert!(policy_find_matching(&policy, "age", PolicyMetric::Psi).unwrap().is_none());
    // Check that a lone star matches everything - Purpose: Allow catch-all policies
    assert!(policy_pattern_matches("*", "anything"));
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check ambiguity
fn policy_two_equal_patterns_are_ambiguous() {
    // Create a policy where two patterns tie - Purpose: Provoke the error
    let text = BASE_POLICY.replace("\"suffix\",\"feature_pattern\":\"*_bucket\"", "\"suffix\",\"feature_pattern\":\"inc*\"");
    // Create the error - Purpose: Check its kind
    let error = policy_find_matching(&policy_from(&text), "income_x", PolicyMetric::Psi).unwrap_err();
    // Check the kind - Purpose: Match the fixture rule
    assert_eq!(error.error_kind, ErrorKind::PolicyAmbiguous);
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check the validator
fn policy_validate_finds_bad_thresholds_waivers_and_secrets() {
    // Create a policy with four mistakes - Purpose: Find them all
    let text = r#"{"schema_name":"policy_file","schema_version":"1","policies":[{"policy_identifier":"p","feature_pattern":"a*b*","metric":"psi","warn_threshold":0.5,"fail_threshold":0.1}],"waivers":[{"waiver_identifier":"w","feature_identifier":"a","metric":"psi"}],"alert_routes":[{"route_identifier":"r","channel":"slack","minimum_severity":"warn","destination_reference":"https://hooks.example.com/raw-secret"}]}"#;
    // Create the list of problem kinds - Purpose: Check them
    let kinds: Vec<ErrorKind> = policy_validate(&policy_from(text), None, 0, false).iter().map(|problem| problem.error_kind).collect();
    // Check that policy and waiver problems were both found - Purpose: Match the requirement
    assert!(kinds.contains(&ErrorKind::PolicyInvalid) && kinds.contains(&ErrorKind::WaiverInvalid));
    // Check that bad pattern, bad thresholds and a raw secret were each reported - Purpose: Report every problem
    assert!(kinds.iter().filter(|kind| **kind == ErrorKind::PolicyInvalid).count() >= 3);
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check the boundary
fn waiver_expiring_at_the_exact_current_time_counts_as_expired() {
    // Create a policy with one waiver - Purpose: Test it
    let text = r#"{"schema_name":"policy_file","schema_version":"1","waivers":[{"waiver_identifier":"w","feature_identifier":"a","metric":"psi","owner":"o","created_at":"2026-12-01T00:00:00Z","expires_at":"2026-12-23T00:00:00Z"}]}"#;
    // Create the policy - Purpose: Test it
    let policy = policy_from(text);
    // Check that it is active one second before - Purpose: Match the rule
    assert_eq!(waiver_find_active(&policy, "a", "psi", 1797984000 - 1).unwrap(), WaiverLookup::Active("w".to_string()));
    // Check that it is expired at the exact moment - Purpose: Match the Refinement edge case
    assert_eq!(waiver_find_active(&policy, "a", "psi", 1797984000).unwrap(), WaiverLookup::Expired("w".to_string()));
    // Check that it covers one metric only - Purpose: Match the waiver rules
    assert_eq!(waiver_find_active(&policy, "a", "kl_div", 0).unwrap(), WaiverLookup::NoneFound);
    // Check that it covers one feature only - Purpose: Match the waiver rules
    assert_eq!(waiver_find_active(&policy, "b", "psi", 0).unwrap(), WaiverLookup::NoneFound);
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check the low-volume rule
fn sample_guard_blocks_thin_data_on_either_side() {
    // Check that either thin side blocks - Purpose: Match the requirement
    assert!(!sample_guard_is_sufficient(50, 50000, 1000) && !sample_guard_is_sufficient(50000, 50, 1000));
    // Check that exactly the minimum is enough - Purpose: Match the boundary
    assert!(sample_guard_is_sufficient(1000, 1000, 1000));
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check the boundary
fn gate_classification_counts_equality_as_a_breach() {
    // Check equality with the fail limit - Purpose: Match the Pseudocode
    assert_eq!(pre_promotion_gate_classify_value(0.25, 0.1, 0.25), Level::Fail);
    // Check equality with the warn limit - Purpose: Match the Pseudocode
    assert_eq!(pre_promotion_gate_classify_value(0.1, 0.1, 0.25), Level::Warn);
    // Check a value below both - Purpose: Match the Pseudocode
    assert_eq!(pre_promotion_gate_classify_value(0.09, 0.1, 0.25), Level::Ok);
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check whole findings lists
fn gate_reports_hash_mismatch_thin_data_and_one_sided_features() {
    // Create the policy - Purpose: Test it
    let policy = policy_from(BASE_POLICY);
    // Create the two sides - Purpose: Provoke three findings
    let (baseline, candidate) = (vec![node("income", Stage::Train, vec![100, 100], Some("h1")), node("gone", Stage::Train, vec![5, 5], None)], vec![node("income", Stage::Prod, vec![100, 100], Some("h2")), node("fresh", Stage::Prod, vec![5, 5], None)]);
    // Create the findings - Purpose: Check them
    let findings = pre_promotion_gate_evaluate_sets(&baseline, &candidate, &BTreeMap::new(), &policy, 0).unwrap();
    // Create the list of metric and level pairs - Purpose: Compare compactly
    let levels: Vec<(String, Level)> = findings.iter().map(|finding| (finding.metric.clone(), finding.level)).collect();
    // Check the hash mismatch - Purpose: Match requirement_transform_hash_rule
    assert!(levels.contains(&("transform_hash".to_string(), Level::HashMismatch)));
    // Check both one-sided findings - Purpose: Never skip silently
    assert!(levels.contains(&("feature_presence".to_string(), Level::Fail)) && levels.contains(&("feature_presence".to_string(), Level::Warn)));
    // Check that nothing unexpected is ok - Purpose: Keep the list honest
    assert!(findings.iter().all(|finding| finding.level != Level::Ok || finding.metric == "psi"));
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check suppression
fn gate_with_too_few_samples_gives_insufficient_data_never_a_breach() {
    // Create the policy - Purpose: Test it
    let policy = policy_from(BASE_POLICY);
    // Create findings with a huge shift but only six samples - Purpose: Provoke suppression
    let findings = pre_promotion_gate_evaluate_sets(&[node("income", Stage::Train, vec![3, 3], None)], &[node("income", Stage::Prod, vec![6, 0], None)], &BTreeMap::new(), &policy, 0).unwrap();
    // Check that one finding exists - Purpose: Match the single insufficient finding
    assert_eq!(findings.len(), 1);
    // Check its level - Purpose: Never a breach on thin data
    assert_eq!(findings[0].level, Level::InsufficientData);
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check scores
fn health_score_follows_the_formula() {
    // Create the policy - Purpose: Test it
    let policy = policy_from(BASE_POLICY);
    // Create an identical pair - Purpose: Get a perfect score
    let half = pre_promotion_gate_evaluate_sets(&[node("income", Stage::Train, vec![500, 500], None)], &[node("income", Stage::Prod, vec![500, 500], None)], &BTreeMap::new(), &policy, 0).unwrap();
    // Check that identical sketches score one hundred - Purpose: Match the formula
    assert_eq!(health_score_for_node(&half.iter().collect::<Vec<_>>()), Some(100));
    // Check the weighted average ignoring unknown scores - Purpose: Match one hundred plus eighty over three
    assert_eq!(health_score_for_graph(&[(Some(100), 0), (Some(40), 1), (None, 5)]), Some(60.0));
    // Check that no known score gives no graph score - Purpose: Match the Pseudocode
    assert_eq!(health_score_for_graph(&[(None, 0)]), None);
    // Check that severities are ordered - Purpose: Support route filtering
    assert!(Severity::Critical > Severity::Warn);
}
