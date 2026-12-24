// Import the node types - Purpose: Build nodes from statistics
use crate::data_model::{DistributionSketch, GuardNode, SketchKind, Stage};
// Import the error helpers - Purpose: Report bad files
use crate::error_model::{error_model_from_json, error_model_new, ErrorKind, GuardResult};
// Import the repeated key checker - Purpose: Refuse a repeated key before parsing
use crate::repeated_json_key_checking::repeated_json_key_checking_check;
// Import the JSON value - Purpose: Walk the statistics document
use serde_json::Value;

// Define a function called importer_tensorflow_number with an optional value - Purpose: Read a number that may be written as text, as protocol buffer JSON often does
fn importer_tensorflow_number(value: Option<&Value>) -> Option<f64> {
    // Return the number inside a number or a text - Purpose: Accept both spellings
    match value? { Value::Number(number) => number.as_f64(), Value::String(text) => text.parse::<f64>().ok(), _ => None }
}

// Define a function called importer_tensorflow_feature_name with a feature - Purpose: Read the feature name from name or path
fn importer_tensorflow_feature_name(feature: &Value) -> Option<String> {
    // Return the name field when present - Purpose: Support the older layout
    if let Some(name) = feature.get("name").and_then(|item| item.as_str()) { return Some(name.to_string()); }
    // Create a list called steps from the path - Purpose: Support the newer layout
    let steps = feature.pointer("/path/step")?.as_array()?;
    // Return the steps joined by dots - Purpose: Give one name
    Some(steps.iter().filter_map(|step| step.as_str()).collect::<Vec<&str>>().join("."))
}

// Define a function called importer_tensorflow_sketch with a feature and a location - Purpose: Turn the statistics of one feature into a sketch
fn importer_tensorflow_sketch(feature: &Value, location: &str) -> GuardResult<Option<DistributionSketch>> {
    // Create a variable called common with the common statistics - Purpose: Read the missing and present counts
    let common = feature.pointer("/numStats/commonStats").or_else(|| feature.pointer("/stringStats/commonStats"));
    // Create a number variable called present - Purpose: Count present values
    let present = importer_tensorflow_number(common.and_then(|item| item.get("numNonMissing"))).unwrap_or(0.0);
    // Create a number variable called missing - Purpose: Count missing values
    let missing = importer_tensorflow_number(common.and_then(|item| item.get("numMissing"))).unwrap_or(0.0);
    // Create an empty sketch with the counts - Purpose: Fill the bins next
    let mut sketch = DistributionSketch { sketch_kind: SketchKind::NumericHistogram, bin_edges: Vec::new(), bin_counts: Vec::new(), category_labels: Vec::new(), category_counts: Vec::new(), quantile_levels: Vec::new(), quantile_values: Vec::new(), distinct_precision: None, distinct_registers: None, null_count: missing as u64, total_count: (present + missing) as u64, minimum: None, maximum: None };
    // Conditional block: If the feature has a numeric histogram then perform the following actions - Purpose: Read its buckets
    if let Some(buckets) = feature.pointer("/numStats/histograms/0/buckets").and_then(|item| item.as_array()) {
        // Create an optional number called low - Purpose: Start the edges
        let low = importer_tensorflow_number(buckets.first().and_then(|bucket| bucket.get("lowValue")));
        // Create a helper called bad - Purpose: Report broken buckets
        let bad = || error_model_new(ErrorKind::SketchIncompatible, "A histogram bucket lacks highValue or sampleCount", location, "Use statistics written by TensorFlow Data Validation");
        // Add the first edge - Purpose: Bound the first bin
        sketch.bin_edges.push(low.ok_or_else(bad)?);
        // Loop block: For each bucket - Purpose: Read its upper edge and count
        for bucket in buckets {
            // Add the upper edge - Purpose: Bound the bin
            sketch.bin_edges.push(importer_tensorflow_number(bucket.get("highValue")).ok_or_else(bad)?);
            // Add the sample count - Purpose: Count the bin
            sketch.bin_counts.push(importer_tensorflow_number(bucket.get("sampleCount")).ok_or_else(bad)?.round() as u64);
        }
        // Return the numeric sketch - Purpose: Finish this feature
        return Ok(Some(sketch));
    }
    // Conditional block: If the feature has a string rank histogram then perform the following actions - Purpose: Read its labels
    if let Some(buckets) = feature.pointer("/stringStats/rankHistogram/buckets").and_then(|item| item.as_array()) {
        // Set the kind to categorical_counts - Purpose: Use label counts
        sketch.sketch_kind = SketchKind::CategoricalCounts;
        // Loop block: For each bucket - Purpose: Read its label and count
        for bucket in buckets {
            // Add the label - Purpose: Name the category
            sketch.category_labels.push(bucket.get("label").and_then(|item| item.as_str()).unwrap_or("").to_string());
            // Add the count - Purpose: Count the category
            sketch.category_counts.push(importer_tensorflow_number(bucket.get("sampleCount")).unwrap_or(0.0).round() as u64);
        }
        // Return the categorical sketch - Purpose: Finish this feature
        return Ok(Some(sketch));
    }
    // Return nothing - Purpose: Skip features that carry no histogram
    Ok(None)
}

// Define a function called importer_tensorflow_parse with bytes, a stage and a location - Purpose: Read a TensorFlow Data Validation statistics file in its JSON form
pub fn importer_tensorflow_parse(bytes: &[u8], stage: Stage, location: &str) -> GuardResult<Vec<GuardNode>> {
    // Refuse a repeated key first - Purpose: Never let the last value silently win
    repeated_json_key_checking_check(bytes, location)?;
    // Parse the JSON - Purpose: Walk the document
    let root: Value = serde_json::from_slice(bytes).map_err(|error| error_model_from_json(&error, location))?;
    // Create the list called features of the first dataset - Purpose: Use the first dataset only
    let features = root.pointer("/datasets/0/features").and_then(|item| item.as_array()).ok_or_else(|| error_model_new(ErrorKind::SchemaInvalid, "The file has no datasets[0].features list", location, "Write the statistics with the JSON form of DatasetFeatureStatisticsList"));
    // Create an empty list called nodes - Purpose: Collect the nodes
    let mut nodes = Vec::new();
    // Loop block: For each feature - Purpose: Build its node
    for feature in features? {
        // Read the feature name or skip it - Purpose: Ignore unnamed entries
        let Some(name) = importer_tensorflow_feature_name(feature) else { continue; };
        // Read the sketch or skip the feature - Purpose: Ignore features with no histogram
        let Some(sketch) = importer_tensorflow_sketch(feature, location)? else { continue; };
        // Add the node - Purpose: Collect it
        nodes.push(GuardNode { node_identifier: String::new(), feature_identifier: name, stage, sample_count: sketch.total_count, distribution_sketch: sketch, transform_hash: None, modality: "tabular".to_string(), owner: String::new(), window_start: None, window_end: None, slice_identifier: None, health_score: None });
    }
    // Sort the nodes by feature - Purpose: Keep output deterministic
    nodes.sort_by(|left, right| left.feature_identifier.cmp(&right.feature_identifier));
    // Return the nodes - Purpose: Hand them to the caller
    Ok(nodes)
}
