// Import the graph and node types - Purpose: Pick the nodes to compare
use crate::data_model::{DistributionSketch, GuardGraph, GuardNode, SketchKind, Stage};
// Import the error helpers - Purpose: Report bad drift text
use crate::error_model::{error_model_new, ErrorKind, GuardResult};
// Import the policy type - Purpose: Judge the drifted node
use crate::policy_model::PolicyFile;
// Import the scorer - Purpose: Reuse the gate
use crate::pre_promotion_gate::pre_promotion_gate_evaluate_sets;
// Import the finding type - Purpose: Return findings
use crate::report_model::FeatureFinding;
// Import the sorted map - Purpose: Pass an empty rolling map
use std::collections::BTreeMap;

// Derive debug and comparison for the drift - Purpose: Test parsing directly
#[derive(Debug, Clone, PartialEq)]
// Define a structure called DriftSpec - Purpose: Hold the parsed injected drift
pub struct DriftSpec {
    // Declare the field feature - Purpose: Name the feature to drift
    pub feature: String,
    // Declare the field shift - Purpose: Move the distribution by that many baseline standard deviations
    pub shift: f64,
    // Declare the field scale - Purpose: Multiply the spread
    pub scale: f64,
    // Declare the field null_rate_add - Purpose: Add that share of missing values
    pub null_rate_add: f64,
}

// Define a function called simulation_parse_drift with text - Purpose: Read feature=income,shift=+0.25 style text
pub fn simulation_parse_drift(text: &str) -> GuardResult<DriftSpec> {
    // Create a helper called bad that builds the error - Purpose: Word every refusal alike
    let bad = |why: String| error_model_new(ErrorKind::ConfigurationInvalid, &why, "inject-drift", "Write it like feature=income,shift=+0.25,scale=1.0,null_rate_add=0.0");
    // Create a drift with neutral values - Purpose: Fill only what the text names
    let mut spec = DriftSpec { feature: String::new(), shift: 0.0, scale: 1.0, null_rate_add: 0.0 };
    // Loop block: For each key=value part - Purpose: Read it
    for part in text.split(',') {
        // Split the part at the equals sign - Purpose: Read key and value
        let (key, value) = part.split_once('=').ok_or_else(|| bad(format!("{} is not key=value", part)))?;
        // Create a helper called number - Purpose: Read numeric values
        let number = || value.trim().trim_start_matches('+').parse::<f64>().map_err(|_| bad(format!("{} is not a number", value)));
        // Conditional block: Pick by key - Purpose: Fill the right field
        match key.trim() {
            // If feature then store the name - Purpose: Say what to drift
            "feature" => spec.feature = value.trim().to_string(),
            // If shift then store the number - Purpose: Move the mean
            "shift" => spec.shift = number()?,
            // If scale then store the number - Purpose: Change the spread
            "scale" => spec.scale = number()?,
            // If null_rate_add then store the number - Purpose: Add missing values
            "null_rate_add" => spec.null_rate_add = number()?,
            // Otherwise refuse the key - Purpose: Never ignore a typo
            other => return Err(bad(format!("{} is not a known drift key", other))),
        }
    }
    // Refuse missing or impossible values - Purpose: Keep the drill meaningful
    if spec.feature.is_empty() || spec.scale <= 0.0 || !(0.0..1.0).contains(&spec.null_rate_add) { return Err(bad("feature is required, scale must be above zero and null_rate_add must be in [0, 1)".to_string())); }
    // Return the drift - Purpose: Hand it to the caller
    Ok(spec)
}

// Define a function called simulation_inject_drift with a sketch and a drift - Purpose: Return a drifted copy of a sketch
pub fn simulation_inject_drift(sketch: &DistributionSketch, spec: &DriftSpec) -> GuardResult<DistributionSketch> {
    // Create a copy called moved - Purpose: Leave the original untouched
    let mut moved = sketch.clone();
    // Conditional block: If the sketch is a histogram then perform the following actions - Purpose: Shift and scale its edges
    if sketch.sketch_kind == SketchKind::NumericHistogram {
        // Create a number variable called total of binned counts - Purpose: Weight the centers
        let total: f64 = sketch.bin_counts.iter().map(|count| *count as f64).sum();
        // Refuse an empty histogram - Purpose: Avoid dividing by zero
        if total == 0.0 { return Err(error_model_new(ErrorKind::SketchIncompatible, "The sketch has no counted values to drift", "sketch", "Use a sketch with counts")); }
        // Create a list called centers of bin midpoints - Purpose: Estimate mean and spread
        let centers: Vec<f64> = sketch.bin_edges.windows(2).map(|pair| (pair[0] + pair[1]) / 2.0).collect();
        // Create a number variable called mean - Purpose: Find the middle
        let mean = centers.iter().zip(&sketch.bin_counts).map(|(center, count)| center * *count as f64).sum::<f64>() / total;
        // Create a number variable called variance - Purpose: Find the spread
        let variance = centers.iter().zip(&sketch.bin_counts).map(|(center, count)| (center - mean).powi(2) * *count as f64).sum::<f64>() / total;
        // Create a number variable called deviation - Purpose: Measure shift in standard deviations
        let deviation = variance.sqrt();
        // Move and scale every edge - Purpose: Apply the drift
        moved.bin_edges = sketch.bin_edges.iter().map(|edge| mean + (edge - mean) * spec.scale + spec.shift * deviation).collect();
    // Conditional block: Otherwise if a shift or scale was asked for then perform the following actions - Purpose: Refuse drifts that cannot apply
    } else if spec.shift != 0.0 || spec.scale != 1.0 {
        // Return a configuration_invalid error - Purpose: Say what is possible
        return Err(error_model_new(ErrorKind::ConfigurationInvalid, "shift and scale apply to numeric_histogram sketches only", "inject-drift", "Use null_rate_add for other sketch kinds"));
    }
    // Create a number variable called added missing values - Purpose: Apply null_rate_add
    let added = (spec.null_rate_add * sketch.total_count as f64).round() as u64;
    // Add them to the null count - Purpose: Raise the missing share
    moved.null_count += added;
    // Add them to the total count - Purpose: Keep counts consistent
    moved.total_count += added;
    // Return the drifted sketch - Purpose: Hand it to the caller
    Ok(moved)
}

// Define a function called simulation_run with a graph, the policy, a drift and the current time - Purpose: Judge a drifted production node against its training node without side effects
pub fn simulation_run(graph: &GuardGraph, policy: &PolicyFile, spec: &DriftSpec, current_time: i64) -> GuardResult<Vec<FeatureFinding>> {
    // Create a helper called find that looks up the feature at a stage - Purpose: Pick the two nodes
    let find = |stage: Stage| graph.nodes.iter().find(|node| node.feature_identifier == spec.feature && node.stage == stage);
    // Refuse a feature without both nodes - Purpose: Say what is missing
    let (Some(train), Some(prod)) = (find(Stage::Train), find(Stage::Prod)) else { return Err(error_model_new(ErrorKind::ConfigurationInvalid, &format!("Feature {} needs both a train node and a prod node in the graph", spec.feature), "graph", "Add the missing node")); };
    // Create a copy of the production node - Purpose: Drift the copy only
    let mut drifted: GuardNode = prod.clone();
    // Replace its sketch with the drifted one - Purpose: Apply the drift
    drifted.distribution_sketch = simulation_inject_drift(&prod.distribution_sketch, spec)?;
    // Update the sample count - Purpose: Keep the node consistent
    drifted.sample_count = drifted.distribution_sketch.total_count;
    // Return the findings from the gate - Purpose: Predict the verdict
    pre_promotion_gate_evaluate_sets(std::slice::from_ref(train), &[drifted], &BTreeMap::new(), policy, current_time)
}
