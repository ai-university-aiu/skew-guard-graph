// Import the serialization traits - Purpose: Let every schema type be read and written as JSON
use serde::{Deserialize, Serialize};

// Derive ordering and serialization for the stage - Purpose: Sort and write stages
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
// Write stage names in snake_case - Purpose: Match the schema
#[serde(rename_all = "snake_case")]
// Define a list of pipeline stages - Purpose: Name where in the pipeline a node was measured
pub enum Stage {
    // Add the stage train - Purpose: Mark training-time sketches
    Train,
    // Add the stage eval - Purpose: Mark evaluation-time sketches
    Eval,
    // Add the stage shadow - Purpose: Mark mirrored candidate sketches
    Shadow,
    // Add the stage prod - Purpose: Mark production sketches
    Prod,
}

// Derive comparison and serialization for the sketch kind - Purpose: Branch on the kind
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
// Write kind names in snake_case - Purpose: Match the schema
#[serde(rename_all = "snake_case")]
// Define a list of sketch kinds - Purpose: Name the four sketch shapes
pub enum SketchKind {
    // Add numeric_histogram - Purpose: Counts of numbers in value ranges
    NumericHistogram,
    // Add categorical_counts - Purpose: Counts of text labels
    CategoricalCounts,
    // Add quantile_summary - Purpose: Values at stated shares of the data
    QuantileSummary,
    // Add distinct_count - Purpose: A HyperLogLog estimate of different values
    DistinctCount,
}

// Derive comparison and serialization for the relation - Purpose: Branch on the link kind
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
// Write relation names in snake_case - Purpose: Match the schema
#[serde(rename_all = "snake_case")]
// Define a list of link relations - Purpose: Name what a graph link means
pub enum Relation {
    // Add feeds_feature - Purpose: An upstream feature feeds a derived feature
    FeedsFeature,
    // Add consumed_by_model - Purpose: A feature is read by a model
    ConsumedByModel,
    // Add promotes_to_stage - Purpose: The same feature moves to the next stage
    PromotesToStage,
}

// Derive comparison and serialization for the metric - Purpose: Branch on the metric
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
// Write metric names in snake_case - Purpose: Match the schema
#[serde(rename_all = "snake_case")]
// Define a list of policy metrics - Purpose: Name the four distribution metrics
pub enum PolicyMetric {
    // Add psi - Purpose: Population Stability Index
    Psi,
    // Add l_inf - Purpose: Largest gap between cumulative distributions
    LInf,
    // Add kl_div - Purpose: Kullback-Leibler divergence
    KlDiv,
    // Add null_rate - Purpose: Difference of missing-value shares
    NullRate,
}

// Derive comparison and serialization for the baseline mode - Purpose: Branch on the mode
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
// Write mode names in snake_case - Purpose: Match the schema
#[serde(rename_all = "snake_case")]
// Define a list of baseline modes - Purpose: Say which baseline a policy uses
pub enum BaselineMode {
    // Add fixed_training - Purpose: Compare with the training baseline only
    FixedTraining,
    // Add rolling - Purpose: Compare with earlier production windows only
    Rolling,
    // Add both - Purpose: Compare with both and treat a fixed-only breach as seasonal
    Both,
}

// Derive comparison and serialization for the hash rule - Purpose: Branch on the rule
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
// Write rule names in snake_case - Purpose: Match the schema
#[serde(rename_all = "snake_case")]
// Define a list of hash rules - Purpose: Say how transform hashes are judged
pub enum HashRule {
    // Add require_equal - Purpose: A differing hash is a finding
    RequireEqual,
    // Add ignore - Purpose: Hashes are not compared
    Ignore,
}

// Derive ordering and serialization for the level - Purpose: Pick the worst level of a feature
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
// Write level names in snake_case - Purpose: Match the schema
#[serde(rename_all = "snake_case")]
// Define a list of finding levels ordered from least to most serious - Purpose: Let the worst level be found with a maximum
pub enum Level {
    // Add ok - Purpose: Nothing to report
    Ok,
    // Add waived - Purpose: A breach covered by a waiver
    Waived,
    // Add insufficient_data - Purpose: Too few samples to judge
    InsufficientData,
    // Add warn - Purpose: Past the warn threshold
    Warn,
    // Add fail - Purpose: Past the fail threshold
    Fail,
    // Add hash_mismatch - Purpose: The transform hash differs
    HashMismatch,
}

// Derive ordering and serialization for the severity - Purpose: Compare severities with route minimums
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
// Write severity names in snake_case - Purpose: Match the schema
#[serde(rename_all = "snake_case")]
// Define a list of alert severities from least to most serious - Purpose: Order alerts for routing
pub enum Severity {
    // Add info - Purpose: For waived breaches
    Info,
    // Add warn - Purpose: For soft problems
    Warn,
    // Add critical - Purpose: For failures
    Critical,
}

// Derive comparison and serialization for the verdict - Purpose: Branch on the verdict
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
// Write verdict names in snake_case - Purpose: Match the schema
#[serde(rename_all = "snake_case")]
// Define a list of verdicts - Purpose: Name the three gate outcomes
pub enum Verdict {
    // Add pass - Purpose: Nothing blocks the release
    Pass,
    // Add warn - Purpose: Something deserves a look
    Warn,
    // Add fail - Purpose: The gate stops the release
    Fail,
}

// Derive cloning, comparison and serialization for the sketch - Purpose: Copy and compare sketches in tests
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
// Define a structure called DistributionSketch - Purpose: Hold one small statistical summary of a feature
pub struct DistributionSketch {
    // Declare the field sketch_kind - Purpose: Say which shape the sketch has
    pub sketch_kind: SketchKind,
    // Declare the optional list bin_edges - Purpose: Bound the histogram bins
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub bin_edges: Vec<f64>,
    // Declare the optional list bin_counts - Purpose: Count values in each bin
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub bin_counts: Vec<u64>,
    // Declare the optional list category_labels - Purpose: Name the categories
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub category_labels: Vec<String>,
    // Declare the optional list category_counts - Purpose: Count each category
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub category_counts: Vec<u64>,
    // Declare the optional list quantile_levels - Purpose: State the shares of the data
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub quantile_levels: Vec<f64>,
    // Declare the optional list quantile_values - Purpose: State the values at those shares
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub quantile_values: Vec<f64>,
    // Declare the optional field distinct_precision - Purpose: Hold the HyperLogLog precision
    #[serde(default, skip_serializing_if = "Option::is_none")] pub distinct_precision: Option<u32>,
    // Declare the optional field distinct_registers - Purpose: Hold the encoded HyperLogLog registers
    #[serde(default, skip_serializing_if = "Option::is_none")] pub distinct_registers: Option<String>,
    // Declare the field null_count - Purpose: Count missing values
    #[serde(default)] pub null_count: u64,
    // Declare the field total_count - Purpose: Count all values including missing ones
    pub total_count: u64,
    // Declare the optional field minimum - Purpose: Record the smallest observed value
    #[serde(default, skip_serializing_if = "Option::is_none")] pub minimum: Option<f64>,
    // Declare the optional field maximum - Purpose: Record the largest observed value
    #[serde(default, skip_serializing_if = "Option::is_none")] pub maximum: Option<f64>,
}

// Define a function called data_model_default_modality - Purpose: Supply tabular when a node names no modality
fn data_model_default_modality() -> String {
    // Return the text tabular - Purpose: Give serde its default value
    "tabular".to_string()
}

// Derive cloning, comparison and serialization for the node - Purpose: Copy and compare nodes in tests
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
// Define a structure called GuardNode - Purpose: Hold one feature measured at one stage
pub struct GuardNode {
    // Declare the field node_identifier - Purpose: Name the node as feature at stage
    #[serde(default)] pub node_identifier: String,
    // Declare the field feature_identifier - Purpose: Name the feature
    pub feature_identifier: String,
    // Declare the field stage - Purpose: Say where the feature was measured
    pub stage: Stage,
    // Declare the field distribution_sketch - Purpose: Hold the statistics
    pub distribution_sketch: DistributionSketch,
    // Declare the field sample_count - Purpose: Equal the total_count of the sketch
    #[serde(default)] pub sample_count: u64,
    // Declare the optional field transform_hash - Purpose: Identify the transform that made the feature
    #[serde(default, skip_serializing_if = "Option::is_none")] pub transform_hash: Option<String>,
    // Declare the field modality - Purpose: Say the kind of data
    #[serde(default = "data_model_default_modality")] pub modality: String,
    // Declare the field owner - Purpose: Name who answers for the feature
    #[serde(default)] pub owner: String,
    // Declare the optional field window_start - Purpose: Bound the data in time
    #[serde(default, skip_serializing_if = "Option::is_none")] pub window_start: Option<String>,
    // Declare the optional field window_end - Purpose: Bound the data in time
    #[serde(default, skip_serializing_if = "Option::is_none")] pub window_end: Option<String>,
    // Declare the optional field slice_identifier - Purpose: Name the golden slice
    #[serde(default, skip_serializing_if = "Option::is_none")] pub slice_identifier: Option<String>,
    // Declare the optional field health_score - Purpose: Hold a computed score when known
    #[serde(default, skip_serializing_if = "Option::is_none")] pub health_score: Option<u32>,
}

// Derive cloning, comparison and serialization for the edge - Purpose: Copy and compare edges in tests
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
// Define a structure called GuardEdge - Purpose: Hold one link of the graph
pub struct GuardEdge {
    // Declare the field source_node_identifier - Purpose: Name where the link starts
    pub source_node_identifier: String,
    // Declare the field target_node_identifier - Purpose: Name where the link ends
    pub target_node_identifier: String,
    // Declare the field relation - Purpose: Say what the link means
    pub relation: Relation,
}

// Derive cloning, comparison and serialization for the model reference - Purpose: Copy and compare models in tests
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
// Define a structure called ModelReference - Purpose: Hold one model that reads features
pub struct ModelReference {
    // Declare the field model_identifier - Purpose: Name the model
    pub model_identifier: String,
    // Declare the field owner - Purpose: Name who owns the model
    #[serde(default)] pub owner: String,
    // Declare the field criticality - Purpose: Say low, medium or high
    pub criticality: String,
    // Declare the field consumed_feature_identifiers - Purpose: List the features the model reads
    #[serde(default)] pub consumed_feature_identifiers: Vec<String>,
}

// Derive cloning, comparison and serialization for the node set - Purpose: Copy and compare node sets in tests
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
// Define a structure called GuardNodeSet - Purpose: Hold a plain list of nodes as a native input file
pub struct GuardNodeSet {
    // Declare the field schema_name - Purpose: Name the schema so readers can reject other files
    pub schema_name: String,
    // Declare the field schema_version - Purpose: Name the schema version
    pub schema_version: String,
    // Declare the field nodes - Purpose: List the nodes
    pub nodes: Vec<GuardNode>,
}

// Derive cloning, comparison and serialization for the graph - Purpose: Copy and compare graphs in tests
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
// Define a structure called GuardGraph - Purpose: Hold the whole health-scored graph
pub struct GuardGraph {
    // Declare the field schema_name - Purpose: Name the schema
    pub schema_name: String,
    // Declare the field schema_version - Purpose: Name the schema version
    pub schema_version: String,
    // Declare the field graph_identifier - Purpose: Name the graph
    pub graph_identifier: String,
    // Declare the field nodes - Purpose: List the nodes
    pub nodes: Vec<GuardNode>,
    // Declare the field edges - Purpose: List the links
    #[serde(default)] pub edges: Vec<GuardEdge>,
    // Declare the field models - Purpose: List the models
    #[serde(default)] pub models: Vec<ModelReference>,
}

// Define a function called data_model_node_identifier with a feature and a stage - Purpose: Build the identifier feature at stage
pub fn data_model_node_identifier(feature_identifier: &str, stage: Stage) -> String {
    // Create a text variable called stage_text holding the stage name - Purpose: Reuse the schema spelling of the stage
    let stage_text = serde_json::to_value(stage).ok().and_then(|value| value.as_str().map(|text| text.to_string())).unwrap_or_default();
    // Return the feature, an at sign and the stage - Purpose: Give the caller the node identifier
    format!("{}@{}", feature_identifier, stage_text)
}

// Define a function called data_model_normalize_node with a node - Purpose: Fill the derived fields of a node read from a file
pub fn data_model_normalize_node(node: &mut GuardNode) {
    // Set node_identifier from the feature and stage - Purpose: Keep the identifier consistent with its parts
    node.node_identifier = data_model_node_identifier(&node.feature_identifier, node.stage);
    // Set sample_count to the sketch total_count - Purpose: Satisfy the rule that the two are equal
    node.sample_count = node.distribution_sketch.total_count;
}
