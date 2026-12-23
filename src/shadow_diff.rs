// Import the node types - Purpose: Build nodes from observations
use crate::data_model::{data_model_normalize_node, DistributionSketch, GuardNode, SketchKind, Stage};
// Import the error helpers - Purpose: Report oversized batches
use crate::error_model::{error_model_new, ErrorKind, GuardResult};
// Import the policy type - Purpose: Score the sketches
use crate::policy_model::PolicyFile;
// Import the scorer - Purpose: Reuse the gate for shadow diffs
use crate::pre_promotion_gate::pre_promotion_gate_evaluate_sets;
// Import the batch types - Purpose: Read mirrored pairs
use crate::report_model::{FeatureFinding, ShadowBatch, ShadowDisagreement, ShadowObservation};
// Import the JSON value - Purpose: Read observed values
use serde_json::Value;
// Import the sorted map - Purpose: Group by feature in a fixed order
use std::collections::BTreeMap;

// Define the in-memory limit on observations - Purpose: Stop a huge batch from exhausting memory
pub const SHADOW_DIFF_MAXIMUM_OBSERVATIONS: usize = 5_000_000;

// Define a function called shadow_diff_label with a value - Purpose: Turn any non-null value into a category label
fn shadow_diff_label(value: &Value) -> String {
    // Return the text itself or the JSON spelling - Purpose: Give each value one label
    match value { Value::String(text) => text.clone(), other => other.to_string() }
}

// Define a function called shadow_diff_edges with sorted values and a bin count - Purpose: Choose equal-frequency bin edges from the production values
fn shadow_diff_edges(sorted: &[f64], bin_count: usize) -> Vec<f64> {
    // Create an empty list called edges - Purpose: Collect the edges
    let mut edges: Vec<f64> = Vec::new();
    // Loop block: For each edge position - Purpose: Pick quantile positions
    for step in 0..=bin_count {
        // Create a number variable called value at that quantile - Purpose: Place the edge
        let value = sorted[step * (sorted.len() - 1) / bin_count];
        // Keep the edge when it is larger than the last - Purpose: Drop repeated edges
        if edges.last().is_none_or(|last| *last < value) { edges.push(value); }
    }
    // Use a one-bin range around a constant feature - Purpose: Keep at least one bin
    if edges.len() < 2 { edges = vec![sorted[0] - 0.5, sorted[0] + 0.5]; }
    // Return the edges - Purpose: Hand them to the caller
    edges
}

// Define a function called shadow_diff_bin_of with edges and a value - Purpose: Find which bin a value falls in, with outside values in the end bins
fn shadow_diff_bin_of(edges: &[f64], value: f64) -> usize {
    // Create a number variable called bins - Purpose: Know the last bin
    let bins = edges.len() - 1;
    // Return the number of interior edges at or below the value - Purpose: Give the bin position
    edges[1..bins].iter().filter(|edge| **edge <= value).count()
}

// Define a function called shadow_diff_node with a feature, stage, modality and sketch - Purpose: Wrap a sketch as a node
fn shadow_diff_node(feature: &str, stage: Stage, modality: &str, sketch: DistributionSketch) -> GuardNode {
    // Create the node - Purpose: Hold the sketch
    let mut node = GuardNode { node_identifier: String::new(), feature_identifier: feature.to_string(), stage, sample_count: 0, distribution_sketch: sketch, transform_hash: None, modality: modality.to_string(), owner: String::new(), window_start: None, window_end: None, slice_identifier: None, health_score: None };
    // Fill the identifier and sample count - Purpose: Keep the node consistent
    data_model_normalize_node(&mut node);
    // Return the node - Purpose: Hand it to the caller
    node
}

// Define a function called shadow_diff_fill_numeric with a group, two sketches and a bin count - Purpose: Fill both sketches as histograms on equal-frequency edges
fn shadow_diff_fill_numeric(group: &[&ShadowObservation], base: &mut DistributionSketch, candidate: &mut DistributionSketch, bin_count: usize) {
    // Create a list called sorted of production numbers - Purpose: Pick edges
    let mut sorted: Vec<f64> = group.iter().filter_map(|item| item.production_value.as_f64()).collect();
    // Sort the list - Purpose: Find quantiles
    sorted.sort_by(|left, right| left.partial_cmp(right).unwrap_or(std::cmp::Ordering::Equal));
    // Create the edge list - Purpose: Bound the bins
    let edges = if sorted.is_empty() { vec![0.0, 1.0] } else { shadow_diff_edges(&sorted, bin_count) };
    // Create zero counts for production - Purpose: Prepare the counting
    base.bin_counts = vec![0; edges.len() - 1];
    // Create zero counts for the candidate - Purpose: Prepare the counting
    candidate.bin_counts = vec![0; edges.len() - 1];
    // Loop block: For each pair - Purpose: Count both values
    for item in group {
        // Count the production value - Purpose: Fill its bin
        if let Some(value) = item.production_value.as_f64() { base.bin_counts[shadow_diff_bin_of(&edges, value)] += 1; }
        // Count the candidate value - Purpose: Fill its bin
        if let Some(value) = item.candidate_value.as_f64() { candidate.bin_counts[shadow_diff_bin_of(&edges, value)] += 1; }
    }
    // Store the edges on production - Purpose: Complete the sketch
    base.bin_edges = edges.clone();
    // Store the edges on the candidate - Purpose: Complete the sketch
    candidate.bin_edges = edges;
}

// Define a function called shadow_diff_fill_categorical with a group and two sketches - Purpose: Fill both sketches as category counts
fn shadow_diff_fill_categorical(group: &[&ShadowObservation], base: &mut DistributionSketch, candidate: &mut DistributionSketch) {
    // Loop block: For each side - Purpose: Count labels
    for (sketch, pick) in [(base, 0), (candidate, 1)] {
        // Create an empty sorted map called counts - Purpose: Tally labels
        let mut counts: BTreeMap<String, u64> = BTreeMap::new();
        // Tally each non-null label - Purpose: Count categories
        for item in group { let value = if pick == 0 { &item.production_value } else { &item.candidate_value }; if !value.is_null() { *counts.entry(shadow_diff_label(value)).or_default() += 1; } }
        // Set the kind - Purpose: Use labels
        sketch.sketch_kind = SketchKind::CategoricalCounts;
        // Store the labels - Purpose: Name the categories
        sketch.category_labels = counts.keys().cloned().collect();
        // Store the counts - Purpose: Count the categories
        sketch.category_counts = counts.values().copied().collect();
    }
}

// Define a function called shadow_diff_count_differing with a group and a tolerance - Purpose: Count the pairs whose values disagree
fn shadow_diff_count_differing(group: &[&ShadowObservation], tolerance: f64) -> u64 {
    // Return how many pairs differ by more than the tolerance - Purpose: Fill the information-only share
    group.iter().filter(|item| !match (&item.production_value, &item.candidate_value) { (Value::Number(left), Value::Number(right)) => (left.as_f64().unwrap_or(0.0) - right.as_f64().unwrap_or(0.0)).abs() <= tolerance, (left, right) => left == right }).count() as u64
}

// Define a function called shadow_diff_build_feature with a feature, its observations, a bin count and a tolerance - Purpose: Build the paired sketches and the disagreement share of one feature
fn shadow_diff_build_feature(feature: &str, group: &[&ShadowObservation], bin_count: usize, tolerance: f64) -> (GuardNode, GuardNode, ShadowDisagreement) {
    // Create a flag called numeric - Purpose: Choose a histogram or category counts
    let numeric = group.iter().all(|item| [&item.production_value, &item.candidate_value].iter().all(|value| value.is_number() || value.is_null()));
    // Create a helper called nulls counting missing values on one side - Purpose: Fill null_count
    let nulls = |pick: &dyn Fn(&ShadowObservation) -> &Value| group.iter().filter(|item| pick(item).is_null()).count() as u64;
    // Create a number variable called total - Purpose: Count the pairs
    let total = group.len() as u64;
    // Create the production sketch - Purpose: Share the common fields
    let mut base = DistributionSketch { sketch_kind: SketchKind::NumericHistogram, bin_edges: Vec::new(), bin_counts: Vec::new(), category_labels: Vec::new(), category_counts: Vec::new(), quantile_levels: Vec::new(), quantile_values: Vec::new(), distinct_precision: None, distinct_registers: None, null_count: nulls(&|item| &item.production_value), total_count: total, minimum: None, maximum: None };
    // Create the candidate sketch from the production one with its own null count - Purpose: Fill it separately
    let mut candidate = DistributionSketch { null_count: nulls(&|item| &item.candidate_value), ..base.clone() };
    // Fill both sketches by value type - Purpose: Build histograms or category counts
    if numeric { shadow_diff_fill_numeric(group, &mut base, &mut candidate, bin_count); } else { shadow_diff_fill_categorical(group, &mut base, &mut candidate); }
    // Create a text variable called modality from the first pair - Purpose: Label the nodes
    let modality = group[0].modality.clone();
    // Create a number variable called share - Purpose: Report the disagreement share
    let share = shadow_diff_count_differing(group, tolerance) as f64 / total as f64;
    // Return the two nodes and the disagreement - Purpose: Hand them to the caller
    (shadow_diff_node(feature, Stage::Prod, &modality, base), shadow_diff_node(feature, Stage::Shadow, &modality, candidate), ShadowDisagreement { feature_identifier: feature.to_string(), modality, pair_count: total, disagreement_share: (share * 1e6).round() / 1e6 })
}

// Define a function called shadow_diff_build_sketches with a batch, a bin count and a tolerance - Purpose: Build paired sketches for every feature of a batch
pub fn shadow_diff_build_sketches(batch: &ShadowBatch, bin_count: usize, tolerance: f64) -> GuardResult<(Vec<GuardNode>, Vec<GuardNode>, Vec<ShadowDisagreement>)> {
    // Conditional block: If the batch is too large or the bin count is zero then perform the following actions - Purpose: Protect memory and avoid division by zero
    if batch.observations.len() > SHADOW_DIFF_MAXIMUM_OBSERVATIONS || bin_count == 0 {
        // Return a configuration_invalid error - Purpose: Say what is wrong
        return Err(error_model_new(ErrorKind::ConfigurationInvalid, "The batch is too large for memory or bin-count is zero", "observations", "Split the batch or raise bin-count above zero"));
    }
    // Create an empty sorted map called groups - Purpose: Group by feature
    let mut groups: BTreeMap<&str, Vec<&ShadowObservation>> = BTreeMap::new();
    // Add each observation to its feature group - Purpose: Prepare per-feature sketches
    for item in &batch.observations { groups.entry(item.feature_identifier.as_str()).or_default().push(item); }
    // Create three empty lists - Purpose: Collect the outputs
    let (mut production, mut candidate, mut shares) = (Vec::new(), Vec::new(), Vec::new());
    // Loop block: For each feature in sorted order - Purpose: Build its sketches
    for (feature, group) in groups {
        // Build the pair and the share - Purpose: Get the parts
        let (left, right, share) = shadow_diff_build_feature(feature, &group, bin_count, tolerance);
        // Add the production node - Purpose: Collect it
        production.push(left);
        // Add the candidate node - Purpose: Collect it
        candidate.push(right);
        // Add the disagreement share - Purpose: Collect it
        shares.push(share);
    }
    // Return the three lists - Purpose: Hand them to the caller
    Ok((production, candidate, shares))
}

// Define a function called shadow_diff_score with two node lists, the policy and the current time - Purpose: Score divergence, treating production as the baseline
pub fn shadow_diff_score(production: &[GuardNode], candidate: &[GuardNode], policy: &PolicyFile, current_time: i64) -> GuardResult<Vec<FeatureFinding>> {
    // Create the findings with the gate - Purpose: Reuse the same rules
    let mut findings = pre_promotion_gate_evaluate_sets(production, candidate, &BTreeMap::new(), policy, current_time)?;
    // Group findings by modality then feature - Purpose: Show results per modality
    findings.sort_by(|left, right| (&left.modality, &left.feature_identifier).cmp(&(&right.modality, &right.feature_identifier)));
    // Return the findings - Purpose: Hand them to the caller
    Ok(findings)
}
