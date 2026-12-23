// Import the blast radius - Purpose: Test it
use skew_guard_graph::blast_radius::blast_radius_compute;
// Import the graph types - Purpose: Build graphs
use skew_guard_graph::data_model::{DistributionSketch, GuardEdge, GuardNode, ModelReference, Relation, SketchKind, Stage};
// Import the error kinds - Purpose: Check refusals
use skew_guard_graph::error_model::ErrorKind;
// Import the graph builder - Purpose: Test it
use skew_guard_graph::graph::graph_build;
// Import the importer - Purpose: Test it
use skew_guard_graph::importer::importer_import;
// Import the output helpers - Purpose: Test them
use skew_guard_graph::output_format::{output_format_canonical_compact, output_format_compute_report_digest, output_format_sha256_hex};
// Import the report types - Purpose: Build reports
use skew_guard_graph::report_model::{GuardReport, ShadowBatch, ShadowObservation};
// Import the shadow builder - Purpose: Test it
use skew_guard_graph::shadow_diff::shadow_diff_build_sketches;
// Import the simulation functions - Purpose: Test them
use skew_guard_graph::simulation::{simulation_inject_drift, simulation_parse_drift};
// Import the time parser - Purpose: Test it
use skew_guard_graph::time_stamp::time_stamp_parse;

// Define a function called node with a feature and a stage - Purpose: Build a plain node
fn node(feature: &str, stage: Stage) -> GuardNode {
    // Create the sketch - Purpose: Hold the statistics
    let sketch = DistributionSketch { sketch_kind: SketchKind::NumericHistogram, bin_edges: vec![0.0, 10.0, 20.0], bin_counts: vec![50, 50], category_labels: vec![], category_counts: vec![], quantile_levels: vec![], quantile_values: vec![], distinct_precision: None, distinct_registers: None, null_count: 0, total_count: 100, minimum: None, maximum: None };
    // Return the node - Purpose: Hand it to the test
    GuardNode { node_identifier: String::new(), feature_identifier: feature.to_string(), stage, distribution_sketch: sketch, sample_count: 100, transform_hash: None, modality: "tabular".to_string(), owner: "team".to_string(), window_start: None, window_end: None, slice_identifier: None, health_score: None }
}

// Define a helper called link that builds an edge - Purpose: Write graphs briefly
fn link(from: &str, to: &str, relation: Relation) -> GuardEdge { GuardEdge { source_node_identifier: from.to_string(), target_node_identifier: to.to_string(), relation } }

// Define a helper called model that builds a model reference - Purpose: Write graphs briefly
fn model(name: &str, features: &[&str]) -> ModelReference { ModelReference { model_identifier: name.to_string(), owner: "owner".to_string(), criticality: "high".to_string(), consumed_feature_identifiers: features.iter().map(|item| item.to_string()).collect() } }

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check the three refusals
fn graph_build_rejects_cycles_duplicates_and_dangling_links() {
    // Create two nodes - Purpose: Link them
    let nodes = vec![node("a", Stage::Prod), node("b", Stage::Prod)];
    // Create a cyclic graph attempt - Purpose: Provoke the refusal
    let cycle = graph_build("g", nodes.clone(), vec![link("a@prod", "b@prod", Relation::FeedsFeature), link("b@prod", "a@prod", Relation::FeedsFeature)], vec![]);
    // Check the cycle error - Purpose: Match the Specification
    assert_eq!(cycle.unwrap_err().error_kind, ErrorKind::GraphCycleDetected);
    // Create a graph with a duplicate node - Purpose: Provoke the refusal
    let duplicate = graph_build("g", vec![node("a", Stage::Prod), node("a", Stage::Prod)], vec![], vec![]);
    // Check the duplicate error - Purpose: Match the Specification
    assert_eq!(duplicate.unwrap_err().error_kind, ErrorKind::ConfigurationInvalid);
    // Create a graph with a dangling link - Purpose: Provoke the refusal
    let dangling = graph_build("g", nodes, vec![link("a@prod", "zzz@prod", Relation::FeedsFeature)], vec![]);
    // Check the dangling error - Purpose: Match the Specification
    assert_eq!(dangling.unwrap_err().error_kind, ErrorKind::ConfigurationInvalid);
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check the diamond case
fn blast_radius_lists_each_model_once_in_hop_order_on_a_diamond() {
    // Create the feature names - Purpose: Build nodes
    let names = ["a", "b", "c", "d", "lonely"];
    // Create the diamond links and model reads - Purpose: Build the graph
    let links = vec![link("a@prod", "b@prod", Relation::FeedsFeature), link("a@prod", "c@prod", Relation::FeedsFeature), link("b@prod", "d@prod", Relation::FeedsFeature), link("c@prod", "d@prod", Relation::FeedsFeature), link("d@prod", "m_end", Relation::ConsumedByModel), link("b@prod", "m_end", Relation::ConsumedByModel), link("a@prod", "m_top", Relation::ConsumedByModel)];
    // Create the graph - Purpose: Test the walk
    let graph = graph_build("g", names.iter().map(|name| node(name, Stage::Prod)).collect(), links, vec![model("m_end", &["d", "b"]), model("m_top", &["a"])]).unwrap();
    // Create the blast radius of feature a - Purpose: Check it
    let result = blast_radius_compute(&graph, "a").unwrap();
    // Create a summary list - Purpose: Compare compactly
    let summary: Vec<(String, u32)> = result.iter().map(|item| (item.model_identifier.clone(), item.hop_distance)).collect();
    // Check that each model appears once with its nearest distance (b feeds m_end directly) - Purpose: Match the acceptance criterion
    assert_eq!(summary, vec![("m_top".to_string(), 1), ("m_end".to_string(), 2)]);
    // Check that a feature nobody reads has an empty radius and no error - Purpose: Match the Refinement edge case
    assert!(blast_radius_compute(&graph, "lonely").unwrap().is_empty());
    // Check that an unknown feature is refused - Purpose: Match the Specification
    assert_eq!(blast_radius_compute(&graph, "nope").unwrap_err().error_kind, ErrorKind::ConfigurationInvalid);
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check the parser
fn time_stamp_parse_reads_utc_instants() {
    // Check the epoch - Purpose: Anchor the count
    assert_eq!(time_stamp_parse("1970-01-01T00:00:00Z"), Some(0));
    // Check a known instant against an independent calculation - Purpose: Match Python
    assert_eq!(time_stamp_parse("2026-12-23T00:00:00Z"), Some(1797984000));
    // Check that a plain date means midnight - Purpose: Accept plain dates
    assert_eq!(time_stamp_parse("2026-12-23"), Some(1797984000));
    // Check that nonsense is refused - Purpose: Refuse bad input
    assert_eq!(time_stamp_parse("not a time"), None);
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check the injection with exact numbers
fn simulation_shift_and_scale_move_the_edges_exactly() {
    // Create a sketch with mean ten and deviation five - Purpose: Predict the result
    let sketch = node("x", Stage::Prod).distribution_sketch;
    // Create the shifted sketch - Purpose: Move by one deviation
    let shifted = simulation_inject_drift(&sketch, &simulation_parse_drift("feature=x,shift=+1").unwrap()).unwrap();
    // Check that edges moved by five - Purpose: Match one standard deviation
    assert_eq!(shifted.bin_edges, vec![5.0, 15.0, 25.0]);
    // Create the scaled sketch - Purpose: Double the spread
    let scaled = simulation_inject_drift(&sketch, &simulation_parse_drift("feature=x,scale=2").unwrap()).unwrap();
    // Check the doubled distances from the mean - Purpose: Match the formula
    assert_eq!(scaled.bin_edges, vec![-10.0, 10.0, 30.0]);
    // Create the sketch with added nulls - Purpose: Add missing values
    let missing = simulation_inject_drift(&sketch, &simulation_parse_drift("feature=x,null_rate_add=0.5").unwrap()).unwrap();
    // Check the added counts - Purpose: Match the Pseudocode
    assert_eq!((missing.null_count, missing.total_count), (50, 150));
    // Check that a typo is refused - Purpose: Never ignore a typo
    assert!(simulation_parse_drift("feature=x,shiftt=1").is_err());
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check the batch builder
fn shadow_build_sketches_counts_pairs_and_disagreement() {
    // Create a helper called observation - Purpose: Write pairs briefly
    let observation = |id: usize, left: f64, right: f64| ShadowObservation { request_identifier: id.to_string(), feature_identifier: "f".to_string(), modality: "text".to_string(), production_value: serde_json::json!(left), candidate_value: serde_json::json!(right), observed_at: String::new() };
    // Create ten pairs where half agree - Purpose: Measure disagreement
    let batch = ShadowBatch { schema_name: "shadow_observation_batch".to_string(), schema_version: "1".to_string(), batch_identifier: "b".to_string(), candidate_identifier: "c".to_string(), observations: (0..10).map(|index| observation(index, index as f64, if index < 5 { index as f64 } else { index as f64 + 100.0 })).collect() };
    // Create the sketches and shares - Purpose: Check them
    let (production, candidate, shares) = shadow_diff_build_sketches(&batch, 2, 0.0).unwrap();
    // Check the sample counts - Purpose: Match the pair count
    assert_eq!((production[0].sample_count, candidate[0].sample_count), (10, 10));
    // Check that half the pairs disagree and the modality is kept - Purpose: Match the construction
    assert!((shares[0].disagreement_share - 0.5).abs() < 1e-9 && shares[0].modality == "text");
    // Check that every candidate value was counted, outside values in the end bin - Purpose: Match the end-bin rule
    assert_eq!(candidate[0].distribution_sketch.bin_counts.iter().sum::<u64>(), 10);
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check determinism helpers
fn output_digest_ignores_identifiers_and_canonical_json_is_sorted() {
    // Create the text of a recorded report - Purpose: Use a real report
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/conformance/fixture_psi_fail/expected_output.txt")).unwrap();
    // Create the parsed report - Purpose: Edit it
    let mut report: GuardReport = serde_json::from_str(&text).unwrap();
    // Create the digest - Purpose: Compare after edits
    let before = output_format_compute_report_digest(&report);
    // Change the identifier - Purpose: Prove it is ignored
    report.report_identifier = "another".to_string();
    // Change the version - Purpose: Prove it is ignored
    report.tool_version = "9.9.9".to_string();
    // Change an alert identifier - Purpose: Prove it is ignored
    report.alerts[0].alert_identifier = "other-alert".to_string();
    // Check that the digest did not change - Purpose: Match the Specification
    assert_eq!(before, output_format_compute_report_digest(&report));
    // Check that it equals the recorded digest - Purpose: Prove the recorded value
    assert_eq!(before, report.report_digest);
    // Check that keys are sorted with no spaces - Purpose: Match canonical JSON
    assert_eq!(output_format_canonical_compact(&serde_json::json!({"b": 1, "a": 2})), "{\"a\":2,\"b\":1}");
    // Check the SHA-256 of abc against the published test vector - Purpose: Prove the hash is standard
    assert_eq!(output_format_sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check the importer set fixture
fn importers_give_identical_sketches_for_the_same_data() {
    // Create the fixture folder - Purpose: Read its files
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/conformance/fixture_importer_set/");
    // Create a helper called read - Purpose: Load files
    let read = |name: &str| std::fs::read(format!("{}{}", folder, name)).unwrap();
    // Create the native nodes - Purpose: The reference answer
    let native = importer_import(&read("baseline.json"), "auto", Stage::Prod, "native").unwrap();
    // Create the table nodes - Purpose: Compare
    let csv = importer_import(&read("table.csv"), "auto", Stage::Prod, "csv").unwrap();
    // Create the Prometheus nodes - Purpose: Compare
    let prometheus = importer_import(&read("histogram.prom"), "auto", Stage::Prod, "prom").unwrap();
    // Create the TensorFlow nodes - Purpose: Compare
    let tensorflow = importer_import(&read("statistics.json"), "auto", Stage::Prod, "tf").unwrap();
    // Check that edges, counts and totals match the native answer - Purpose: Prove the four readers agree
    for other in [&csv, &prometheus, &tensorflow] { assert_eq!(other[0].distribution_sketch.bin_edges, native[0].distribution_sketch.bin_edges); assert_eq!(other[0].distribution_sketch.bin_counts, native[0].distribution_sketch.bin_counts); assert_eq!(other[0].distribution_sketch.total_count, native[0].distribution_sketch.total_count); }
    // Check that an unbuilt format is refused honestly - Purpose: Never fake a reader
    assert!(importer_import(b"x", "whylogs", Stage::Prod, "x").is_err());
}
