// Import the level type - Purpose: Recognize hash mismatches and thin data
use crate::data_model::Level;
// Import the finding type - Purpose: Read observed values and limits
use crate::report_model::FeatureFinding;

// Define a function called health_score_for_node with the findings of one node - Purpose: Summarize a node as a whole number from zero to one hundred
pub fn health_score_for_node(findings: &[&FeatureFinding]) -> Option<u32> {
    // Conditional block: If any finding is a hash mismatch then perform the following actions - Purpose: Give such a node the lowest score
    if findings.iter().any(|finding| finding.level == Level::HashMismatch) {
        // Return zero - Purpose: Mark a changed transform as unhealthy
        return Some(0);
    }
    // Create a list called judged without insufficient_data findings - Purpose: Score only judged metrics
    let judged: Vec<&&FeatureFinding> = findings.iter().filter(|finding| finding.level != Level::InsufficientData).collect();
    // Conditional block: If nothing was judged then perform the following actions - Purpose: Report an unknown score
    if judged.is_empty() {
        // Return nothing - Purpose: Mean the score is unknown
        return None;
    }
    // Create a number variable called worst_ratio with initial value zero - Purpose: Find the metric closest to its fail limit
    let mut worst_ratio = 0.0_f64;
    // Loop block: For each judged finding - Purpose: Compare its value with its fail limit
    for finding in judged {
        // Create a number variable called ratio of observed value to fail limit - Purpose: Handle a zero limit without dividing by zero
        let ratio = if finding.fail_threshold > 0.0 { finding.observed_value / finding.fail_threshold } else if finding.observed_value > 0.0 { f64::INFINITY } else { 0.0 };
        // Keep the larger ratio - Purpose: Find the worst case
        worst_ratio = worst_ratio.max(ratio);
    }
    // Return one hundred times one minus the smaller of one and the ratio, rounded - Purpose: Apply the Specification formula
    Some((100.0 * (1.0 - worst_ratio.min(1.0))).round() as u32)
}

// Define a function called health_score_for_graph with score and downstream-model-count pairs - Purpose: Average the known node scores weighted by the models downstream
pub fn health_score_for_graph(scores: &[(Option<u32>, usize)]) -> Option<f64> {
    // Create two number variables called weighted_total and weight_total, both zero - Purpose: Accumulate the weighted average
    let (mut weighted_total, mut weight_total) = (0.0_f64, 0.0_f64);
    // Loop block: For each node with its model count - Purpose: Add known scores only
    for (score, models) in scores {
        // Conditional block: If the score is known then perform the following actions - Purpose: Skip unknown scores
        if let Some(value) = score {
            // Create a number variable called weight of one plus the models - Purpose: Count widely used features more
            let weight = 1.0 + *models as f64;
            // Add weight times score - Purpose: Build the numerator
            weighted_total += weight * *value as f64;
            // Add the weight - Purpose: Build the denominator
            weight_total += weight;
        }
    }
    // Return the weighted average rounded to two decimals, or nothing when no score is known - Purpose: Give a stable summary number
    if weight_total == 0.0 { None } else { Some((weighted_total / weight_total * 100.0).round() / 100.0) }
}
