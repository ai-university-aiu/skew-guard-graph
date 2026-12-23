// Import the node types - Purpose: Build nodes from histograms
use crate::data_model::{DistributionSketch, GuardNode, SketchKind, Stage};
// Import the error helpers - Purpose: Report bad histograms
use crate::error_model::{error_model_new, ErrorKind, GuardResult};
// Import the sorted map - Purpose: Keep features in a fixed order
use std::collections::BTreeMap;

// Define a function called importer_prometheus_bucket_line with a line - Purpose: Read one bucket line into a name, an upper edge and a cumulative count
fn importer_prometheus_bucket_line(line: &str) -> Option<(String, f64, f64)> {
    // Split the line at the bucket marker - Purpose: Separate name from labels
    let (name_part, rest) = line.split_once("_bucket{")?;
    // Split the labels from the value - Purpose: Read both
    let (labels, value_text) = rest.split_once('}')?;
    // Find the le label value - Purpose: Get the upper edge
    let le_text = labels.split(',').find_map(|label| label.trim().strip_prefix("le=\"")?.strip_suffix('"'))?;
    // Create a number variable called edge - Purpose: Read infinity as the last bucket
    let edge = if le_text == "+Inf" { f64::INFINITY } else { le_text.parse::<f64>().ok()? };
    // Return the name, edge and count - Purpose: Hand the parts to the caller
    Some((name_part.trim().to_string(), edge, value_text.split_whitespace().next()?.parse::<f64>().ok()?))
}

// Define a function called importer_prometheus_parse with text, a stage and a location - Purpose: Read Prometheus histogram text into guard nodes
pub fn importer_prometheus_parse(text: &str, stage: Stage, location: &str) -> GuardResult<Vec<GuardNode>> {
    // Create an empty sorted map called groups - Purpose: Collect buckets per histogram name
    let mut groups: BTreeMap<String, Vec<(f64, f64)>> = BTreeMap::new();
    // Loop block: For each non-comment line - Purpose: Find the bucket lines
    for line in text.lines().filter(|line| !line.trim_start().starts_with('#')) {
        // Store the bucket under its histogram name - Purpose: Group the buckets
        if let Some((name, edge, count)) = importer_prometheus_bucket_line(line) { groups.entry(name).or_default().push((edge, count)); }
    }
    // Create an empty list called nodes - Purpose: Collect the nodes
    let mut nodes = Vec::new();
    // Loop block: For each histogram in name order - Purpose: Build its node
    for (name, mut buckets) in groups {
        // Sort the buckets by upper edge - Purpose: Make cumulative counts readable
        buckets.sort_by(|left, right| left.0.partial_cmp(&right.0).unwrap_or(std::cmp::Ordering::Equal));
        // Create a helper called bad that builds the error - Purpose: Name the histogram
        let bad = |why: &str| error_model_new(ErrorKind::SketchIncompatible, &format!("Histogram {}: {}", name, why), location, "Provide at least two finite buckets with non-decreasing counts and an +Inf bucket");
        // Create a number variable called total from the +Inf bucket - Purpose: Know the whole count
        let total = buckets.iter().find(|(edge, _)| edge.is_infinite()).map(|(_, count)| *count).ok_or_else(|| bad("there is no +Inf bucket"))?;
        // Create a list called finite of the finite buckets - Purpose: Build the bin edges
        let finite: Vec<(f64, f64)> = buckets.iter().filter(|(edge, _)| edge.is_finite()).copied().collect();
        // Refuse unusable histograms - Purpose: Never guess
        if finite.len() < 2 || finite.windows(2).any(|pair| pair[1].1 < pair[0].1) || finite.iter().any(|(_, count)| *count > total) { return Err(bad("the buckets are too few or not cumulative")); }
        // Create a number variable called bins - Purpose: Size the count list
        let bins = finite.len() - 1;
        // Create the list called counts with mass below the first edge in the first bin and mass above the last edge in the last bin - Purpose: Match the end-bin rule used for re-binning
        let counts: Vec<u64> = (0..bins).map(|index| { let below = if index == 0 { 0.0 } else { finite[index].1 }; let above = if index == bins - 1 { total } else { finite[index + 1].1 }; (above - below).round() as u64 }).collect();
        // Create the sketch - Purpose: Hold the statistics
        let sketch = DistributionSketch { sketch_kind: SketchKind::NumericHistogram, bin_edges: finite.iter().map(|(edge, _)| *edge).collect(), bin_counts: counts, category_labels: Vec::new(), category_counts: Vec::new(), quantile_levels: Vec::new(), quantile_values: Vec::new(), distinct_precision: None, distinct_registers: None, null_count: 0, total_count: total.round() as u64, minimum: None, maximum: None };
        // Add the node - Purpose: Collect it
        nodes.push(GuardNode { node_identifier: String::new(), feature_identifier: name, stage, sample_count: sketch.total_count, distribution_sketch: sketch, transform_hash: None, modality: "tabular".to_string(), owner: String::new(), window_start: None, window_end: None, slice_identifier: None, health_score: None });
    }
    // Return the nodes - Purpose: Hand them to the caller
    Ok(nodes)
}
