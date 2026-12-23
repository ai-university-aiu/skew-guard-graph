// Import the property testing tools - Purpose: Generate many random inputs
use proptest::prelude::*;
// Import the data types - Purpose: Build sketches and graphs
use skew_guard_graph::data_model::{DistributionSketch, GuardNode, Relation, SketchKind, Stage};
// Import the metrics - Purpose: Test them
use skew_guard_graph::metric::{metric_kullback_leibler_divergence, metric_l_infinity_distance, metric_null_rate_difference, metric_population_stability_index};
// Import the blast radius - Purpose: Test it
use skew_guard_graph::blast_radius::blast_radius_compute;
// Import the graph builder - Purpose: Build graphs
use skew_guard_graph::graph::graph_build;
// Import the link types - Purpose: Build graphs
use skew_guard_graph::data_model::{GuardEdge, ModelReference};
// Import the merge - Purpose: Test it
use skew_guard_graph::sketch::sketch_merge;

// Define a strategy called counts_pair that makes two count lists of equal length - Purpose: Feed the metric properties
fn counts_pair() -> impl Strategy<Value = (Vec<f64>, Vec<f64>)> { (2usize..8).prop_flat_map(|length| (proptest::collection::vec(0u32..10000, length), proptest::collection::vec(0u32..10000, length))).prop_map(|(left, right)| (left.iter().map(|item| *item as f64).collect(), right.iter().map(|item| *item as f64).collect())) }

// Define a helper called sketch that builds a histogram with unit bins - Purpose: Generate sketches
fn sketch(counts: Vec<u64>, nulls: u64) -> DistributionSketch { DistributionSketch { sketch_kind: SketchKind::NumericHistogram, bin_edges: (0..=counts.len()).map(|index| index as f64).collect(), total_count: counts.iter().sum::<u64>() + nulls, bin_counts: counts, category_labels: vec![], category_counts: vec![], quantile_levels: vec![], quantile_values: vec![], distinct_precision: None, distinct_registers: None, null_count: nulls, minimum: None, maximum: None } }

// Start a block of property tests - Purpose: Run each many times with random inputs
proptest! {
    // Mark the next function as a test - Purpose: Let cargo run it
    #[test]
    // Define a property - Purpose: Check non-negativity
    fn psi_and_kl_are_never_negative_and_zero_for_identical((left, right) in counts_pair()) {
        // Check psi is not negative - Purpose: Match the Refinement property
        prop_assert!(metric_population_stability_index(&left, &right) >= -1e-12);
        // Check kl_div is not negative - Purpose: Match the Refinement property
        prop_assert!(metric_kullback_leibler_divergence(&left, &right) >= -1e-12);
        // Check identical inputs give zero psi - Purpose: Match the Refinement property
        prop_assert!(metric_population_stability_index(&left, &left).abs() < 1e-12);
        // Check identical inputs give zero kl_div - Purpose: Match the Refinement property
        prop_assert!(metric_kullback_leibler_divergence(&right, &right).abs() < 1e-12);
    }
    // Mark the next function as a test - Purpose: Let cargo run it
    #[test]
    // Define a property - Purpose: Check symmetry
    fn psi_is_symmetric_on_identical_edges((left, right) in counts_pair()) {
        // Create both orders - Purpose: Compare them
        let (forward, backward) = (metric_population_stability_index(&left, &right), metric_population_stability_index(&right, &left));
        // Check they agree - Purpose: Match the Refinement property
        prop_assert!((forward - backward).abs() < 1e-9 * (1.0 + forward.abs()));
    }
    // Mark the next function as a test - Purpose: Let cargo run it
    #[test]
    // Define a property - Purpose: Check the bounds
    fn l_inf_and_null_rate_stay_between_zero_and_one((left, right) in counts_pair(), nulls_left in 0u64..1000, nulls_right in 0u64..1000) {
        // Create the l_inf value - Purpose: Check it
        let distance = metric_l_infinity_distance(&left, &right);
        // Check the bounds - Purpose: Match the Refinement property
        prop_assert!((0.0..=1.0).contains(&distance));
        // Create the null rate value - Purpose: Check it
        let rate = metric_null_rate_difference(&sketch(vec![5, 5], nulls_left), &sketch(vec![5, 5], nulls_right));
        // Check the bounds - Purpose: Match the Refinement property
        prop_assert!((0.0..=1.0).contains(&rate));
    }
    // Mark the next function as a test - Purpose: Let cargo run it
    #[test]
    // Define a property - Purpose: Check order independence
    fn merging_histograms_in_any_order_gives_the_same_counts(first in proptest::collection::vec(0u64..1000, 4), second in proptest::collection::vec(0u64..1000, 4), third in proptest::collection::vec(0u64..1000, 4)) {
        // Create three sketches on equal edges - Purpose: Merge them
        let (one, two, three) = (sketch(first, 1), sketch(second, 2), sketch(third, 3));
        // Create one order - Purpose: Compare
        let forward = sketch_merge(&[one.clone(), two.clone(), three.clone()], "t").unwrap();
        // Create another order - Purpose: Compare
        let backward = sketch_merge(&[three, one, two], "t").unwrap();
        // Check equal counts - Purpose: Match the Refinement property
        prop_assert_eq!(forward.bin_counts, backward.bin_counts);
    }
    // Mark the next function as a test - Purpose: Let cargo run it
    #[test]
    // Define a property - Purpose: Check graph independence
    fn an_unrelated_feature_never_changes_another_blast_radius(extra in 0usize..5) {
        // Create a helper called node - Purpose: Build nodes
        let node = |name: &str| GuardNode { node_identifier: String::new(), feature_identifier: name.to_string(), stage: Stage::Prod, distribution_sketch: sketch(vec![1, 1], 0), sample_count: 2, transform_hash: None, modality: "tabular".to_string(), owner: "o".to_string(), window_start: None, window_end: None, slice_identifier: None, health_score: None };
        // Create one model - Purpose: Give a feature a victim
        let model = ModelReference { model_identifier: "m".to_string(), owner: "o".to_string(), criticality: "low".to_string(), consumed_feature_identifiers: vec!["b".to_string()] };
        // Create one link - Purpose: Connect a to b
        let link = GuardEdge { source_node_identifier: "a@prod".to_string(), target_node_identifier: "b@prod".to_string(), relation: Relation::FeedsFeature };
        // Create the small graph - Purpose: Measure before
        let small = graph_build("g", vec![node("a"), node("b")], vec![link.clone()], vec![model.clone()]).unwrap();
        // Create unrelated feature names - Purpose: Add them
        let names: Vec<String> = (0..extra).map(|index| format!("extra{}", index)).collect();
        // Create the node list - Purpose: Extend it
        let mut nodes = vec![node("a"), node("b")];
        // Add the unrelated nodes - Purpose: Grow the graph
        nodes.extend(names.iter().map(|name| node(name)));
        // Create the larger graph - Purpose: Measure after
        let large = graph_build("g", nodes, vec![link], vec![model]).unwrap();
        // Check the blast radius is unchanged - Purpose: Match the Refinement property
        prop_assert_eq!(blast_radius_compute(&small, "a").unwrap(), blast_radius_compute(&large, "a").unwrap());
    }
}
