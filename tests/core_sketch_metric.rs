// Import the sketch types - Purpose: Build sketches in tests
use skew_guard_graph::data_model::{DistributionSketch, SketchKind};
// Import the error kinds - Purpose: Check refusals
use skew_guard_graph::error_model::ErrorKind;
// Import the metrics - Purpose: Test them
use skew_guard_graph::metric::{metric_compute, metric_kullback_leibler_divergence, metric_l_infinity_distance, metric_null_rate_difference, metric_population_stability_index};
// Import the metric names - Purpose: Call metric_compute
use skew_guard_graph::data_model::PolicyMetric;
// Import the sketch functions - Purpose: Test them
use skew_guard_graph::sketch::{sketch_aligned_counts, sketch_merge, sketch_rebin_to_edges, sketch_to_proportions, sketch_validate};

// Define a function called histogram with edges, counts and nulls - Purpose: Build a numeric histogram sketch quickly
fn histogram(edges: Vec<f64>, counts: Vec<u64>, nulls: u64) -> DistributionSketch {
    // Create a number variable called total - Purpose: Fill total_count
    let total = counts.iter().sum::<u64>() + nulls;
    // Return the sketch - Purpose: Hand it to the test
    DistributionSketch { sketch_kind: SketchKind::NumericHistogram, bin_edges: edges, bin_counts: counts, category_labels: vec![], category_counts: vec![], quantile_levels: vec![], quantile_values: vec![], distinct_precision: None, distinct_registers: None, null_count: nulls, total_count: total, minimum: None, maximum: None }
}

// Define a function called categories with labels and counts - Purpose: Build a categorical sketch quickly
fn categories(labels: &[&str], counts: Vec<u64>) -> DistributionSketch {
    // Return the sketch - Purpose: Hand it to the test
    DistributionSketch { sketch_kind: SketchKind::CategoricalCounts, bin_edges: vec![], bin_counts: vec![], category_labels: labels.iter().map(|label| label.to_string()).collect(), category_counts: counts.clone(), quantile_levels: vec![], quantile_values: vec![], distinct_precision: None, distinct_registers: None, null_count: 0, total_count: counts.iter().sum(), minimum: None, maximum: None }
}

// Define a helper called close that compares two numbers within a tiny gap - Purpose: Avoid exact floating-point equality
fn close(left: f64, right: f64) -> bool { (left - right).abs() < 1e-9 }

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check shares against a hand calculation
fn sketch_proportions_are_smoothed_by_half_a_pseudo_count() {
    // Create the shares of counts one and three - Purpose: Get the smoothed shares
    let shares = sketch_to_proportions(&[1.0, 3.0]);
    // Check that the shares are three tenths and seven tenths - Purpose: Match the hand calculation 1.5 over 5 and 3.5 over 5
    assert!(close(shares[0], 0.3) && close(shares[1], 0.7));
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check re-binning with exact numbers
fn sketch_rebin_splits_a_bin_by_linear_interpolation() {
    // Create the re-binned counts - Purpose: Split each bin in two
    let counts = sketch_rebin_to_edges(&[0.0, 10.0, 20.0], &[10.0, 10.0], &[0.0, 5.0, 10.0, 15.0, 20.0]);
    // Check that every new bin holds five - Purpose: Match the straight-line split
    assert_eq!(counts, vec![5.0, 5.0, 5.0, 5.0]);
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check the outside-range rule
fn sketch_rebin_puts_mass_outside_the_range_in_the_end_bins() {
    // Create the re-binned counts of a range wholly above the target - Purpose: Test the edge case
    let counts = sketch_rebin_to_edges(&[100.0, 110.0], &[10.0], &[0.0, 10.0, 20.0]);
    // Check that all mass is in the last bin - Purpose: Avoid an error and give a large metric instead
    assert_eq!(counts, vec![0.0, 10.0]);
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check merging
fn sketch_merge_adds_counts_on_equal_edges_in_any_order() {
    // Create two sketches on equal edges - Purpose: Merge them
    let (first, second) = (histogram(vec![0.0, 1.0, 2.0], vec![1, 2], 1), histogram(vec![0.0, 1.0, 2.0], vec![3, 4], 2));
    // Create the merge in one order - Purpose: Compare orders
    let forward = sketch_merge(&[first.clone(), second.clone()], "test").unwrap();
    // Create the merge in the other order - Purpose: Compare orders
    let backward = sketch_merge(&[second, first], "test").unwrap();
    // Check the merged counts, nulls and total - Purpose: Match the hand sums
    assert_eq!((forward.bin_counts.clone(), forward.null_count, forward.total_count), (vec![4, 6], 3, 13));
    // Check that the order does not matter - Purpose: Prove the merge is order independent
    assert_eq!(forward.bin_counts, backward.bin_counts);
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check refusals
fn sketch_validate_rejects_not_a_number_and_unsorted_edges() {
    // Create a sketch with a not-a-number edge - Purpose: Test the refusal
    let nan = histogram(vec![0.0, f64::NAN], vec![1], 0);
    // Create a sketch with descending edges - Purpose: Test the refusal
    let unsorted = histogram(vec![2.0, 1.0], vec![1], 0);
    // Check the first refusal - Purpose: Match the Refinement edge case
    assert_eq!(sketch_validate(&nan, "x").unwrap_err().error_kind, ErrorKind::SketchIncompatible);
    // Check the second refusal - Purpose: Match the Specification
    assert_eq!(sketch_validate(&unsorted, "x").unwrap_err().error_kind, ErrorKind::SketchIncompatible);
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check the conversion
fn sketch_quantile_summary_converts_to_a_histogram() {
    // Create an empty sketch to edit - Purpose: Build a quantile summary
    let mut summary = histogram(vec![], vec![], 0);
    // Set the kind - Purpose: Make it a summary
    summary.sketch_kind = SketchKind::QuantileSummary;
    // Set the levels - Purpose: State the shares
    summary.quantile_levels = vec![0.0, 0.5, 1.0];
    // Set the values - Purpose: State the cut points
    summary.quantile_values = vec![0.0, 10.0, 20.0];
    // Set the total - Purpose: Scale the shares
    summary.total_count = 100;
    // Create a histogram baseline - Purpose: Align against it
    let target = histogram(vec![0.0, 10.0, 20.0], vec![50, 50], 0);
    // Create the aligned counts - Purpose: Convert the summary
    let (_, aligned) = sketch_aligned_counts(&target, &summary, "x").unwrap();
    // Check that each half holds fifty - Purpose: Match the level gaps
    assert!(close(aligned[0], 50.0) && close(aligned[1], 50.0));
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check label alignment
fn sketch_categories_use_an_other_labels_bin() {
    // Create two categorical sketches - Purpose: Align them
    let (baseline, candidate) = (categories(&["a", "b"], vec![10, 10]), categories(&["a", "c"], vec![5, 15]));
    // Create the aligned counts - Purpose: Test the alignment
    let (left, right) = sketch_aligned_counts(&baseline, &candidate, "x").unwrap();
    // Check that label c lands in other_labels - Purpose: Match the Refinement edge case
    assert_eq!((left, right), (vec![10.0, 10.0, 0.0], vec![5.0, 0.0, 15.0]));
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check the four metrics against numbers worked out independently
fn metric_values_match_hand_calculations() {
    // Create the two count lists - Purpose: Use the worked example
    let (base, cand) = ([10.0, 10.0], [20.0, 0.0]);
    // Check the population stability index - Purpose: Match the independent Python value
    assert!(close(metric_population_stability_index(&base, &cand), 1.768367650811575));
    // Check the divergence - Purpose: Match the independent Python value
    assert!(close(metric_kullback_leibler_divergence(&base, &cand), 0.5806312464403061));
    // Check the largest cumulative gap - Purpose: Match one half
    assert!(close(metric_l_infinity_distance(&base, &cand), 0.5));
    // Create sketches with zero and twenty percent nulls - Purpose: Test the null rate
    let (clean, missing) = (histogram(vec![0.0, 1.0], vec![100], 0), histogram(vec![0.0, 1.0], vec![80], 20));
    // Check the null rate difference - Purpose: Match twenty percent
    assert!(close(metric_null_rate_difference(&clean, &missing), 0.2));
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check the zero and empty edge cases
fn metric_identical_inputs_and_empty_inputs_give_zero_without_dividing_by_zero() {
    // Check identical counts give zero - Purpose: Match the Refinement
    assert!(close(metric_population_stability_index(&[5.0, 7.0], &[5.0, 7.0]), 0.0));
    // Create an empty histogram - Purpose: Test total_count zero
    let empty = histogram(vec![0.0, 1.0, 2.0], vec![0, 0], 0);
    // Create the psi of two empty sketches - Purpose: Avoid division by zero
    let value = metric_compute(PolicyMetric::Psi, &empty, &empty, "x").unwrap().unwrap();
    // Check that the value is finite and zero - Purpose: Match the edge case
    assert!(value.is_finite() && value.abs() < 1e-12);
    // Check that l_inf stays within one when one side is empty - Purpose: Keep the metric bounded
    assert!(metric_l_infinity_distance(&[0.0, 0.0], &[3.0, 0.0]) <= 1.0);
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check smoothing
fn metric_zero_baseline_bin_gives_a_finite_value() {
    // Check that a zero baseline bin gives a finite number - Purpose: Match the Refinement edge case
    assert!(metric_population_stability_index(&[0.0, 100.0], &[50.0, 50.0]).is_finite());
}
