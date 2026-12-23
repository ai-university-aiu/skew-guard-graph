// Import the shared types - Purpose: Judge features
use crate::data_model::{BaselineMode, GuardNode, HashRule, Level, PolicyMetric};
// Import the error helpers - Purpose: Report faults
use crate::error_model::{error_model_new, ErrorKind, GuardResult};
// Import the metric functions - Purpose: Measure drift
use crate::metric::{metric_compute, metric_name, METRIC_ORDER};
// Import the policy functions - Purpose: Find limits
use crate::policy::{policy_find_matching, policy_unmatched_level};
// Import the policy types - Purpose: Read limits
use crate::policy_model::{PolicyFile, ThresholdPolicy};
// Import the finding type - Purpose: Build findings
use crate::report_model::FeatureFinding;
// Import the low-volume rule - Purpose: Avoid alarms on thin data
use crate::sample_guard::sample_guard_is_sufficient;
// Import the sketch check - Purpose: Refuse bad sketches early
use crate::sketch::sketch_validate;
// Import the waiver lookup - Purpose: Apply waivers
use crate::waiver::{waiver_find_active, WaiverLookup};
// Import the sorted collections - Purpose: Keep order fixed
use std::collections::{BTreeMap, BTreeSet};

// Define a structure called FeaturePair - Purpose: Hold the nodes compared for one feature
pub struct FeaturePair<'a> {
    // Declare the field baseline - Purpose: Hold the fixed baseline node
    pub baseline: &'a GuardNode,
    // Declare the field candidate - Purpose: Hold the candidate node
    pub candidate: &'a GuardNode,
    // Declare the field rolling - Purpose: Hold the merged rolling baseline when known
    pub rolling: Option<&'a GuardNode>,
}

// Define the outcomes of one measurement - Purpose: Separate no-bins, too-few-samples and a number
enum Measure { NotApplicable, Thin, Value(f64) }

// Define a function called pre_promotion_gate_classify_value with a value and two limits - Purpose: Say whether a number breaches a limit
pub fn pre_promotion_gate_classify_value(observed_value: f64, warn_threshold: f64, fail_threshold: f64) -> Level {
    // Return fail, warn or ok, counting equality as a breach - Purpose: Follow the Pseudocode rule
    if observed_value >= fail_threshold { Level::Fail } else if observed_value >= warn_threshold { Level::Warn } else { Level::Ok }
}

// Define a function called gate_finding with a pair, metric, level, reason, value, limits and explanation - Purpose: Build one finding in one place
fn gate_finding(pair: &FeaturePair, metric: &str, level: Level, reason: &str, observed: f64, limits: (f64, f64), explanation: String) -> FeatureFinding {
    // Return the finding with the sample counts and owner copied from the nodes - Purpose: Keep findings complete
    FeatureFinding { feature_identifier: pair.candidate.feature_identifier.clone(), baseline_stage: Some(pair.baseline.stage), candidate_stage: Some(pair.candidate.stage), metric: metric.to_string(), observed_value: observed, warn_threshold: limits.0, fail_threshold: limits.1, baseline_sample_count: pair.baseline.sample_count, candidate_sample_count: pair.candidate.sample_count, node_health_score: None, explanation, level, reason_code: reason.to_string(), waiver_identifier: None, waiver_expired: false, modality: pair.candidate.modality.clone(), owner: pair.candidate.owner.clone() }
}

// Define a function called gate_measure with two nodes, a metric and its policy - Purpose: Measure one metric, or say that data is too thin
fn gate_measure(baseline: &GuardNode, candidate: &GuardNode, metric: PolicyMetric, item: &ThresholdPolicy) -> GuardResult<Measure> {
    // Return Thin when either side has too few samples - Purpose: Never report a breach on thin data
    if !sample_guard_is_sufficient(baseline.sample_count, candidate.sample_count, item.min_sample_size) { return Ok(Measure::Thin); }
    // Create a text variable called location - Purpose: Name the feature in errors
    let location = format!("feature {}", candidate.feature_identifier);
    // Return the measured value or NotApplicable - Purpose: Skip metrics that need bins on a distinct count
    Ok(match metric_compute(metric, &baseline.distribution_sketch, &candidate.distribution_sketch, &location)? { Some(value) => Measure::Value(value), None => Measure::NotApplicable })
}

// Define a function called gate_apply_waiver with a finding, the policy and the current time - Purpose: Turn a covered breach into a waived finding
fn gate_apply_waiver(finding: &mut FeatureFinding, policy: &PolicyFile, current_time: i64) -> GuardResult<()> {
    // Return at once unless the finding is a breach - Purpose: Waivers cover breaches only
    if !matches!(finding.level, Level::Warn | Level::Fail | Level::HashMismatch) { return Ok(()); }
    // Conditional block: Look up a waiver for this feature and metric - Purpose: Decide whether the breach is covered
    match waiver_find_active(policy, &finding.feature_identifier, &finding.metric, current_time)? {
        // If active then mark the finding waived and name the waiver - Purpose: Show the auditor the waiver used
        WaiverLookup::Active(identifier) => { finding.level = Level::Waived; finding.reason_code = "waived_breach".to_string(); finding.waiver_identifier = Some(identifier); }
        // If expired then keep the true level and flag the lapse - Purpose: Let the alert say the waiver ended
        WaiverLookup::Expired(identifier) => { finding.waiver_expired = true; finding.waiver_identifier = Some(identifier); }
        // If none then do nothing - Purpose: Leave the breach as it is
        WaiverLookup::NoneFound => {}
    }
    // Return success - Purpose: Finish
    Ok(())
}

// Define a function called gate_hash_finding with a pair, the policy and the current time - Purpose: Apply the transform hash rule
fn gate_hash_finding(pair: &FeaturePair, policy: &PolicyFile, current_time: i64) -> GuardResult<Option<FeatureFinding>> {
    // Create a flag called required with initial value false - Purpose: Learn whether any matching policy demands equal hashes
    let mut required = false;
    // Set required when any matching policy requires equal hashes - Purpose: Respect the hash_rule setting
    for metric in METRIC_ORDER { if let Some(item) = policy_find_matching(policy, &pair.candidate.feature_identifier, metric)? { required |= item.hash_rule == HashRule::RequireEqual; } }
    // Return nothing unless both hashes exist - Purpose: Compare only when both sides know their transform
    let (Some(before), Some(after)) = (&pair.baseline.transform_hash, &pair.candidate.transform_hash) else { return Ok(None); };
    // Return nothing when the rule is off or the hashes are equal - Purpose: Report only real mismatches
    if !required || before == after { return Ok(None); }
    // Create a text variable called text with the plain-English explanation - Purpose: Say it plainly
    let text = format!("Feature {} changed its transform hash from {} to {}, so the transform that produced it is not the one used in training.", pair.candidate.feature_identifier, before, after);
    // Create the hash_mismatch finding - Purpose: Report the mismatch
    let mut finding = gate_finding(pair, "transform_hash", Level::HashMismatch, "transform_hash_mismatch", 1.0, (0.0, 1.0), text);
    // Apply any waiver for transform_hash - Purpose: Allow a reviewed exception
    gate_apply_waiver(&mut finding, policy, current_time)?;
    // Return the finding - Purpose: Hand it to the caller
    Ok(Some(finding))
}

// Define a function called gate_explain with a pair, metric, value, level and policy - Purpose: Write the plain-English explanation
fn gate_explain(pair: &FeaturePair, metric: &str, observed: f64, level: Level, item: &ThresholdPolicy) -> String {
    // Create a number variable called limit - Purpose: Name the limit that was crossed or approached
    let limit = if level == Level::Fail { item.fail_threshold } else { item.warn_threshold };
    // Create a text variable called word - Purpose: Say how the value compares with the limit
    let word = match level { Level::Fail => "at or above the fail limit", Level::Warn => "at or above the warn limit", _ => "below the warn limit" };
    // Return the sentence naming feature, metric, number and limit - Purpose: Satisfy the say-it-plainly principle
    format!("Feature {} has {} {:.4}, which is {} of {:.4} (baseline {} samples, candidate {} samples).", pair.candidate.feature_identifier, metric, observed, word, limit, pair.baseline.sample_count, pair.candidate.sample_count)
}

// Define a function called gate_choose with a policy and the fixed and rolling values - Purpose: Combine the baselines by the baseline mode
fn gate_choose(item: &ThresholdPolicy, fixed: Option<f64>, rolling: Option<f64>) -> (Level, f64, &'static str) {
    // Create a helper called classify using the policy limits - Purpose: Judge each value
    let classify = |value: f64| pre_promotion_gate_classify_value(value, item.warn_threshold, item.fail_threshold);
    // Conditional block: Choose by mode and the values present - Purpose: Apply the baseline rules
    match (item.baseline_mode, fixed, rolling) {
        // If rolling mode then judge the rolling value - Purpose: Use only the rolling baseline
        (BaselineMode::Rolling, _, Some(value)) => (classify(value), value, "threshold_breach"),
        // If both mode with both values then perform the following actions - Purpose: Detect seasonal shifts
        (BaselineMode::Both, Some(fixed_value), Some(rolling_value)) => {
            // Create the two levels - Purpose: Compare them
            let (fixed_level, rolling_level) = (classify(fixed_value), classify(rolling_value));
            // Return warn with the reason seasonal_shift_suspected when only the fixed baseline fails - Purpose: Warn instead of failing on an expected swing
            if fixed_level == Level::Fail && rolling_level != Level::Fail { return (Level::Warn, fixed_value, "seasonal_shift_suspected"); }
            // Return the worse of the two - Purpose: Never hide a breach against either baseline
            if rolling_level > fixed_level { (rolling_level, rolling_value, "threshold_breach") } else { (fixed_level, fixed_value, "threshold_breach") }
        }
        // Otherwise judge the fixed value - Purpose: Use the training baseline
        (_, Some(value), _) => (classify(value), value, "threshold_breach"),
        // Otherwise return ok - Purpose: Cover the impossible case safely
        _ => (Level::Ok, 0.0, "none"),
    }
}

// Define a function called gate_metric_finding with a pair, metric, its policy, the policy file and the current time - Purpose: Produce the finding for one metric
fn gate_metric_finding(pair: &FeaturePair, metric: PolicyMetric, item: &ThresholdPolicy, policy: &PolicyFile, current_time: i64) -> GuardResult<Option<FeatureFinding>> {
    // Create a text variable called name - Purpose: Name the metric in output
    let name = metric_name(metric);
    // Create the pair called limits - Purpose: Copy the limits into the finding
    let limits = (item.warn_threshold, item.fail_threshold);
    // Create a helper called thin that builds an insufficient_data finding - Purpose: Report thin data in one wording
    let thin = |text: String| gate_finding(pair, name, Level::InsufficientData, "insufficient_data", 0.0, limits, text);
    // Create a text variable called text with the thin-data explanation - Purpose: Say why nothing was judged
    let text = format!("Feature {} has too few samples for {} (baseline {}, candidate {}, minimum {}), so no statistical breach is reported.", pair.candidate.feature_identifier, name, pair.baseline.sample_count, pair.candidate.sample_count, item.min_sample_size);
    // Create the fixed measurement unless the mode is rolling - Purpose: Measure against training
    let fixed = if item.baseline_mode == BaselineMode::Rolling { None } else { Some(gate_measure(pair.baseline, pair.candidate, metric, item)?) };
    // Create the rolling measurement when a rolling node exists - Purpose: Measure against recent windows
    let rolling = match (item.baseline_mode, pair.rolling) { (BaselineMode::FixedTraining, _) => None, (_, Some(node)) => Some(gate_measure(node, pair.candidate, metric, item)?), (_, None) => None };
    // Conditional block: Unpack the measurements - Purpose: Handle thin and missing data first
    let (fixed_value, rolling_value) = match (&fixed, &rolling, item.baseline_mode) {
        // If not applicable then skip the metric - Purpose: Distinct counts have no bins
        (Some(Measure::NotApplicable), _, _) => return Ok(None),
        // If the fixed side is thin then report insufficient_data - Purpose: Suppress the breach
        (Some(Measure::Thin), _, _) => return Ok(Some(thin(text))),
        // If rolling mode has no rolling node then report insufficient_data - Purpose: Say that history is missing
        (_, None, BaselineMode::Rolling) => return Ok(Some(thin(format!("Feature {} has no rolling baseline yet; {} earlier windows are needed.", pair.candidate.feature_identifier, item.rolling_window_count)))),
        // If the rolling side is thin in rolling mode then report insufficient_data - Purpose: Suppress the breach
        (_, Some(Measure::Thin), BaselineMode::Rolling) => return Ok(Some(thin(text))),
        // Otherwise read the numbers that exist - Purpose: Judge them
        (fixed_measure, rolling_measure, _) => (if let Some(Measure::Value(value)) = fixed_measure { Some(*value) } else { None }, if let Some(Measure::Value(value)) = rolling_measure { Some(*value) } else { None }),
    };
    // Create the level, value and reason by the baseline mode - Purpose: Decide the outcome
    let (level, observed, reason) = gate_choose(item, fixed_value, rolling_value);
    // Create a text variable called reason that says none for an ok level - Purpose: Avoid calling a healthy metric a breach
    let reason = if level == Level::Ok { "none" } else { reason };
    // Create the finding without text - Purpose: Fill the explanation next
    let mut finding = gate_finding(pair, name, level, reason, observed, limits, String::new());
    // Set the explanation - Purpose: Say it plainly
    finding.explanation = if reason == "seasonal_shift_suspected" { format!("Feature {} breaches the fixed baseline on {} ({:.4}) but not the rolling baseline, so a seasonal shift is suspected.", pair.candidate.feature_identifier, name, observed) } else { gate_explain(pair, name, observed, level, item) };
    // Apply any waiver - Purpose: Allow reviewed exceptions
    gate_apply_waiver(&mut finding, policy, current_time)?;
    // Return the finding - Purpose: Hand it to the caller
    Ok(Some(finding))
}

// Define a function called pre_promotion_gate_evaluate_feature with a pair, the policy and the current time - Purpose: Produce every finding for one feature
pub fn pre_promotion_gate_evaluate_feature(pair: &FeaturePair, policy: &PolicyFile, current_time: i64) -> GuardResult<Vec<FeatureFinding>> {
    // Create an empty list called findings - Purpose: Collect them
    let mut findings: Vec<FeatureFinding> = Vec::new();
    // Add the hash finding when there is one - Purpose: Apply the transform hash rule
    findings.extend(gate_hash_finding(pair, policy, current_time)?);
    // Create a flag called matched with initial value false - Purpose: Learn whether any policy covers the feature
    let mut matched = false;
    // Loop block: For each metric in fixed order - Purpose: Judge them all
    for metric in METRIC_ORDER {
        // Find the governing policy or skip the metric - Purpose: Judge only covered metrics
        let Some(item) = policy_find_matching(policy, &pair.candidate.feature_identifier, metric)? else { continue; };
        // Set matched to true - Purpose: Note that a policy applies
        matched = true;
        // Add the finding for this metric - Purpose: Report it
        findings.extend(gate_metric_finding(pair, metric, &item, policy, current_time)?);
    }
    // Create a flag called seen_thin with initial value false - Purpose: Report thin data only once per feature
    let mut seen_thin = false;
    // Keep only the first insufficient_data finding - Purpose: Avoid four copies of one message
    findings.retain(|finding| { let keep = finding.level != Level::InsufficientData || !seen_thin; seen_thin |= finding.level == Level::InsufficientData; keep });
    // Add the unmatched finding when no policy applied - Purpose: Follow unmatched_feature_level
    if !matched { findings.extend(gate_unmatched(pair, policy)); }
    // Return the findings - Purpose: Hand them to the caller
    Ok(findings)
}

// Define a function called gate_unmatched with a pair and the policy - Purpose: Report a feature that no policy covers
fn gate_unmatched(pair: &FeaturePair, policy: &PolicyFile) -> Option<FeatureFinding> {
    // Create a level from unmatched_feature_level or return nothing for ignore - Purpose: Follow the setting
    let level = match policy_unmatched_level(policy).as_str() { "ignore" => return None, "fail" => Level::Fail, _ => Level::Warn };
    // Create a text variable called text - Purpose: Say why
    let text = format!("Feature {} matches no policy, so unmatched_feature_level decides its level.", pair.candidate.feature_identifier);
    // Return a policy_missing finding - Purpose: Never skip a feature silently
    Some(gate_finding(pair, "policy_missing", level, "threshold_breach", 1.0, (0.0, 1.0), text))
}

// Define a function called gate_presence with a feature, the node that exists and which side it is on - Purpose: Report a feature that exists on one side only
fn gate_presence(feature: &str, node: &GuardNode, in_candidate: bool) -> FeatureFinding {
    // Create the level, fail limit and text for this side - Purpose: Treat a dropped feature as a failure and a new one as a warning
    let (level, fail, text) = if in_candidate { (Level::Warn, 2.0, format!("Feature {} is new in the candidate and has no baseline.", feature)) } else { (Level::Fail, 1.0, format!("Feature {} is in the baseline but missing from the candidate.", feature)) };
    // Return the presence finding - Purpose: Never skip a one-sided feature silently
    FeatureFinding { feature_identifier: feature.to_string(), baseline_stage: if in_candidate { None } else { Some(node.stage) }, candidate_stage: if in_candidate { Some(node.stage) } else { None }, metric: "feature_presence".to_string(), observed_value: 1.0, warn_threshold: 0.0, fail_threshold: fail, baseline_sample_count: if in_candidate { 0 } else { node.sample_count }, candidate_sample_count: if in_candidate { node.sample_count } else { 0 }, node_health_score: None, explanation: text, level, reason_code: "threshold_breach".to_string(), waiver_identifier: None, waiver_expired: false, modality: node.modality.clone(), owner: node.owner.clone() }
}

// Define a function called gate_index with nodes and a side name - Purpose: Index nodes by feature and validate their sketches
fn gate_index<'a>(nodes: &'a [GuardNode], side: &str) -> GuardResult<BTreeMap<String, &'a GuardNode>> {
    // Create an empty sorted map called index - Purpose: Hold one node per feature
    let mut index = BTreeMap::new();
    // Loop block: For each node - Purpose: Check and store it
    for node in nodes {
        // Validate the sketch - Purpose: Refuse bad sketches early
        sketch_validate(&node.distribution_sketch, &format!("{} feature {}", side, node.feature_identifier))?;
        // Refuse a feature that appears twice - Purpose: Avoid ambiguous comparisons
        if index.insert(node.feature_identifier.clone(), node).is_some() { return Err(error_model_new(ErrorKind::ConfigurationInvalid, &format!("Feature {} appears twice on the {} side", node.feature_identifier, side), side, "Keep one node per feature on each side")); }
    }
    // Return the index - Purpose: Hand it to the caller
    Ok(index)
}

// Define a function called pre_promotion_gate_evaluate_sets with baseline nodes, candidate nodes, rolling nodes, the policy and the current time - Purpose: Judge every feature in sorted order
pub fn pre_promotion_gate_evaluate_sets(baseline: &[GuardNode], candidate: &[GuardNode], rolling: &BTreeMap<String, GuardNode>, policy: &PolicyFile, current_time: i64) -> GuardResult<Vec<FeatureFinding>> {
    // Create the two indexes - Purpose: Match features by name
    let (before, after) = (gate_index(baseline, "baseline")?, gate_index(candidate, "candidate")?);
    // Create a sorted set called names of every feature on either side - Purpose: Visit each feature once
    let names: BTreeSet<&String> = before.keys().chain(after.keys()).collect();
    // Create an empty list called findings - Purpose: Collect them
    let mut findings = Vec::new();
    // Loop block: For each feature in sorted order - Purpose: Keep output deterministic
    for name in names {
        // Conditional block: Check which sides have the feature - Purpose: Report one-sided features
        match (before.get(name), after.get(name)) {
            // If both sides have it then evaluate the pair - Purpose: Do the real comparison
            (Some(left), Some(right)) => findings.extend(pre_promotion_gate_evaluate_feature(&FeaturePair { baseline: left, candidate: right, rolling: rolling.get(name) }, policy, current_time)?),
            // If only the baseline has it then report it missing - Purpose: Never skip silently
            (Some(left), None) => findings.push(gate_presence(name, left, false)),
            // If only the candidate has it then report it new - Purpose: Never skip silently
            (None, Some(right)) => findings.push(gate_presence(name, right, true)),
            // If neither has it then do nothing - Purpose: Cover the impossible case
            (None, None) => {}
        }
    }
    // Return the findings - Purpose: Hand them to the caller
    Ok(findings)
}
