// Define a function called sample_guard_is_sufficient with two sample counts and a minimum - Purpose: Decide whether a statistical breach may be reported at all
pub fn sample_guard_is_sufficient(baseline_sample_count: u64, candidate_sample_count: u64, min_sample_size: u64) -> bool {
    // Conditional block: If either side has fewer samples than the minimum then perform the following actions - Purpose: Stop alerts built on thin data
    if baseline_sample_count < min_sample_size || candidate_sample_count < min_sample_size {
        // Return false - Purpose: Tell the caller to report insufficient_data instead
        return false;
    }
    // Return true - Purpose: Allow the metric to be judged
    true
}
