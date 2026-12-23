// Import the sketch and metric types - Purpose: Compute metrics on sketches
use crate::data_model::{DistributionSketch, PolicyMetric, SketchKind};
// Import the result alias - Purpose: Pass sketch errors upward
use crate::error_model::GuardResult;
// Import the sketch helpers - Purpose: Align bins and compute shares
use crate::sketch::{sketch_aligned_counts, sketch_to_proportions};

// Define the fixed order of the four metrics - Purpose: Make findings come out in one stable order
pub const METRIC_ORDER: [PolicyMetric; 4] = [PolicyMetric::Psi, PolicyMetric::LInf, PolicyMetric::KlDiv, PolicyMetric::NullRate];

// Define a function called metric_name with a metric - Purpose: Give the schema spelling of a metric
pub fn metric_name(metric: PolicyMetric) -> &'static str {
    // Conditional block: Choose by metric - Purpose: Return one fixed word per metric
    match metric {
        // If psi then return the word psi - Purpose: Match the schema
        PolicyMetric::Psi => "psi",
        // If l_inf then return the word l_inf - Purpose: Match the schema
        PolicyMetric::LInf => "l_inf",
        // If kl_div then return the word kl_div - Purpose: Match the schema
        PolicyMetric::KlDiv => "kl_div",
        // If null_rate then return the word null_rate - Purpose: Match the schema
        PolicyMetric::NullRate => "null_rate",
    }
}

// Define a function called metric_population_stability_index with two count lists - Purpose: Measure how far one distribution moved from another
pub fn metric_population_stability_index(baseline_counts: &[f64], candidate_counts: &[f64]) -> f64 {
    // Create a list called baseline_shares of smoothed shares - Purpose: Avoid zero shares
    let baseline_shares = sketch_to_proportions(baseline_counts);
    // Create a list called candidate_shares of smoothed shares - Purpose: Avoid zero shares
    let candidate_shares = sketch_to_proportions(candidate_counts);
    // Create a number variable called result with initial value zero - Purpose: Accumulate the sum over bins
    let mut result = 0.0;
    // Loop block: For each bin in order - Purpose: Add every bin in a fixed order for determinism
    for position in 0..baseline_shares.len() {
        // Add candidate minus baseline share times the natural log of their ratio - Purpose: Apply the PSI formula
        result += (candidate_shares[position] - baseline_shares[position]) * (candidate_shares[position] / baseline_shares[position]).ln();
    }
    // Return result - Purpose: Give the caller the index
    result
}

// Define a function called metric_kullback_leibler_divergence with two count lists - Purpose: Measure the divergence of the candidate from the baseline
pub fn metric_kullback_leibler_divergence(baseline_counts: &[f64], candidate_counts: &[f64]) -> f64 {
    // Create a list called baseline_shares of smoothed shares - Purpose: Avoid zero shares
    let baseline_shares = sketch_to_proportions(baseline_counts);
    // Create a list called candidate_shares of smoothed shares - Purpose: Avoid zero shares
    let candidate_shares = sketch_to_proportions(candidate_counts);
    // Create a number variable called result with initial value zero - Purpose: Accumulate the sum over bins
    let mut result = 0.0;
    // Loop block: For each bin in order - Purpose: Add every bin in a fixed order for determinism
    for position in 0..baseline_shares.len() {
        // Add candidate share times the natural log of the share ratio - Purpose: Apply the divergence formula
        result += candidate_shares[position] * (candidate_shares[position] / baseline_shares[position]).ln();
    }
    // Return result - Purpose: Give the caller the divergence
    result
}

// Define a function called metric_l_infinity_distance with two count lists - Purpose: Measure the largest gap between two cumulative distributions
pub fn metric_l_infinity_distance(baseline_counts: &[f64], candidate_counts: &[f64]) -> f64 {
    // Create a number variable called baseline_total - Purpose: Turn counts into shares
    let baseline_total: f64 = baseline_counts.iter().sum();
    // Create a number variable called candidate_total - Purpose: Turn counts into shares
    let candidate_total: f64 = candidate_counts.iter().sum();
    // Create the running sums and the largest gap, all zero - Purpose: Track cumulative shares
    let (mut baseline_running, mut candidate_running, mut largest) = (0.0, 0.0, 0.0_f64);
    // Loop block: For each bin in order - Purpose: Compare cumulative shares at every bin edge
    for position in 0..baseline_counts.len() {
        // Add the baseline share of this bin - Purpose: Extend the baseline cumulative share
        baseline_running += if baseline_total > 0.0 { baseline_counts[position] / baseline_total } else { 0.0 };
        // Add the candidate share of this bin - Purpose: Extend the candidate cumulative share
        candidate_running += if candidate_total > 0.0 { candidate_counts[position] / candidate_total } else { 0.0 };
        // Keep the larger of the largest gap and this gap - Purpose: Find the maximum difference
        largest = largest.max((baseline_running - candidate_running).abs());
    }
    // Return the largest gap capped at one - Purpose: Absorb rounding so the value stays within zero and one
    largest.min(1.0)
}

// Define a function called metric_null_rate_difference with two sketches - Purpose: Measure the change in the share of missing values
pub fn metric_null_rate_difference(baseline: &DistributionSketch, candidate: &DistributionSketch) -> f64 {
    // Create a helper called share that divides nulls by the total and gives zero for an empty sketch - Purpose: Avoid dividing by zero
    let share = |sketch: &DistributionSketch| if sketch.total_count == 0 { 0.0 } else { sketch.null_count as f64 / sketch.total_count as f64 };
    // Return the absolute difference of the two shares - Purpose: Give the caller the null rate change
    (share(candidate) - share(baseline)).abs()
}

// Define a function called metric_compute with a metric, two sketches and a location - Purpose: Compute one metric, or nothing when the sketch kind has no bins
pub fn metric_compute(metric: PolicyMetric, baseline: &DistributionSketch, candidate: &DistributionSketch, location: &str) -> GuardResult<Option<f64>> {
    // Conditional block: If the metric is null_rate then perform the following actions - Purpose: Use the missing-value shares, which need no bins
    if metric == PolicyMetric::NullRate {
        // Return the null rate difference - Purpose: Answer without aligning bins
        return Ok(Some(metric_null_rate_difference(baseline, candidate)));
    }
    // Conditional block: If either sketch is a distinct count then perform the following actions - Purpose: Skip metrics that need bins
    if baseline.sketch_kind == SketchKind::DistinctCount || candidate.sketch_kind == SketchKind::DistinctCount {
        // Return nothing - Purpose: Say the metric does not apply
        return Ok(None);
    }
    // Align both sketches on the baseline bins - Purpose: Compare like with like
    let (baseline_counts, candidate_counts) = sketch_aligned_counts(baseline, candidate, location)?;
    // Conditional block: Pick the formula by metric - Purpose: Call the matching function
    let value = match metric {
        // If psi then compute the index - Purpose: Use the PSI formula
        PolicyMetric::Psi => metric_population_stability_index(&baseline_counts, &candidate_counts),
        // If l_inf then compute the largest gap - Purpose: Use the cumulative gap
        PolicyMetric::LInf => metric_l_infinity_distance(&baseline_counts, &candidate_counts),
        // Otherwise compute the divergence - Purpose: Use the divergence formula
        _ => metric_kullback_leibler_divergence(&baseline_counts, &candidate_counts),
    };
    // Return the value - Purpose: Hand the number to the caller
    Ok(Some(value))
}
