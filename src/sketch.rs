// Import the sketch types - Purpose: Work on sketches
use crate::data_model::{DistributionSketch, SketchKind};
// Import the error helpers - Purpose: Report incompatible sketches
use crate::error_model::{error_model_new, ErrorKind, GuardResult};
// Import the sorted map - Purpose: Align category labels in a fixed order
use std::collections::BTreeMap;

// Define a function called sketch_incompatible with a message and a location - Purpose: Build the sketch_incompatible error in one place
fn sketch_incompatible(message: &str, location: &str) -> crate::error_model::GuardError {
    // Return the error with a standard remediation - Purpose: Keep every refusal worded alike
    error_model_new(ErrorKind::SketchIncompatible, message, location, "Provide a finite, ascending and well-formed sketch")
}

// Define a function called sketch_check_ascending with values, a name and a location - Purpose: Reject lists that are not finite and ascending
fn sketch_check_ascending(values: &[f64], name: &str, location: &str) -> GuardResult<()> {
    // Loop block: For each value with its position - Purpose: Check every number
    for (index, value) in values.iter().enumerate() {
        // Conditional block: If the value is not finite then perform the following actions - Purpose: Refuse not-a-number and infinite values
        if !value.is_finite() {
            // Return a sketch_incompatible error - Purpose: Stop before any metric divides by it
            return Err(sketch_incompatible(&format!("{} holds a value that is not finite", name), location));
        }
        // Conditional block: If the value is smaller than its predecessor then perform the following actions - Purpose: Refuse unsorted lists
        if index > 0 && values[index] < values[index - 1] {
            // Return a sketch_incompatible error - Purpose: Stop before bins are built from it
            return Err(sketch_incompatible(&format!("{} is not ascending", name), location));
        }
    }
    // Return success - Purpose: Tell the caller the list is fine
    Ok(())
}

// Define a function called sketch_validate with a sketch and a location - Purpose: Check the field rules of one sketch
pub fn sketch_validate(sketch: &DistributionSketch, location: &str) -> GuardResult<()> {
    // Create a number variable called counted holding every binned count - Purpose: Compare it with the total
    let counted: u64 = sketch.bin_counts.iter().sum::<u64>() + sketch.category_counts.iter().sum::<u64>();
    // Conditional block: If the counts exceed the total then perform the following actions - Purpose: Refuse counts that cannot be true
    if counted + sketch.null_count > sketch.total_count {
        // Return a sketch_incompatible error - Purpose: Stop contradictory input
        return Err(sketch_incompatible("The counts plus the null count exceed total_count", location));
    }
    // Conditional block: Check the fields that the sketch kind needs - Purpose: Apply the right rule per kind
    match sketch.sketch_kind {
        // If the kind is numeric_histogram then perform the following actions - Purpose: Check edges and counts
        SketchKind::NumericHistogram => {
            // Check that bin_edges are finite and ascending - Purpose: Make bins well defined
            sketch_check_ascending(&sketch.bin_edges, "bin_edges", location)?;
            // Conditional block: If there are not exactly one more edge than counts then perform the following actions - Purpose: Enforce the bin rule
            if sketch.bin_edges.len() < 2 || sketch.bin_edges.len() != sketch.bin_counts.len() + 1 {
                // Return a sketch_incompatible error - Purpose: Stop malformed histograms
                return Err(sketch_incompatible("bin_edges must hold one more number than bin_counts", location));
            }
        }
        // If the kind is categorical_counts then perform the following actions - Purpose: Check labels and counts
        SketchKind::CategoricalCounts => {
            // Conditional block: If labels and counts differ in length then perform the following actions - Purpose: Enforce parallel lists
            if sketch.category_labels.len() != sketch.category_counts.len() {
                // Return a sketch_incompatible error - Purpose: Stop malformed categories
                return Err(sketch_incompatible("category_labels and category_counts must be the same length", location));
            }
        }
        // If the kind is quantile_summary then perform the following actions - Purpose: Check levels and values
        SketchKind::QuantileSummary => {
            // Check that levels are finite and ascending - Purpose: Make the summary usable
            sketch_check_ascending(&sketch.quantile_levels, "quantile_levels", location)?;
            // Check that values are finite and ascending - Purpose: Make the summary usable
            sketch_check_ascending(&sketch.quantile_values, "quantile_values", location)?;
            // Create a flag called levels_ok that is true when every level lies between zero and one - Purpose: Enforce the level range
            let levels_ok = sketch.quantile_levels.iter().all(|level| *level >= 0.0 && *level <= 1.0);
            // Conditional block: If the lists are short, unequal or out of range then perform the following actions - Purpose: Refuse unusable summaries
            if !levels_ok || sketch.quantile_levels.len() != sketch.quantile_values.len() || sketch.quantile_values.len() < 2 {
                // Return a sketch_incompatible error - Purpose: Stop malformed summaries
                return Err(sketch_incompatible("A quantile_summary needs at least two parallel levels between zero and one and values", location));
            }
        }
        // If the kind is distinct_count then do nothing - Purpose: Accept the estimator fields as they are
        SketchKind::DistinctCount => {}
    }
    // Return success - Purpose: Tell the caller the sketch is fine
    Ok(())
}

// Define a function called sketch_to_proportions with counts - Purpose: Turn counts into shares smoothed by half a pseudo-count per bin
pub fn sketch_to_proportions(counts: &[f64]) -> Vec<f64> {
    // Create a number variable called total holding the sum of the counts - Purpose: Know the denominator
    let total: f64 = counts.iter().sum();
    // Create a number variable called denominator adding half a pseudo-count per bin - Purpose: Keep shares summing to one after smoothing
    let denominator = total + 0.5 * counts.len() as f64;
    // Return each count plus one half divided by the denominator - Purpose: Never produce a zero share, so logarithms stay finite
    counts.iter().map(|count| (count + 0.5) / denominator).collect()
}

// Define a function called sketch_histogram_parts with a sketch and a location - Purpose: Read any numeric-like sketch as edges and counts
pub fn sketch_histogram_parts(sketch: &DistributionSketch, location: &str) -> GuardResult<(Vec<f64>, Vec<f64>)> {
    // Conditional block: Choose by sketch kind - Purpose: Convert quantile summaries to histograms
    match sketch.sketch_kind {
        // If numeric_histogram then return its edges and counts as numbers - Purpose: Use the histogram as it is
        SketchKind::NumericHistogram => Ok((sketch.bin_edges.clone(), sketch.bin_counts.iter().map(|count| *count as f64).collect())),
        // If quantile_summary then perform the following actions - Purpose: Build bins between neighboring quantile values
        SketchKind::QuantileSummary => {
            // Create a number variable called known holding the count of present values - Purpose: Scale shares to counts
            let known = (sketch.total_count - sketch.null_count) as f64;
            // Create a list called counts of the level gaps times known - Purpose: Give each bin the share between its quantiles
            let counts = sketch.quantile_levels.windows(2).map(|pair| (pair[1] - pair[0]) * known).collect();
            // Return the quantile values as edges with those counts - Purpose: Hand back the converted histogram
            Ok((sketch.quantile_values.clone(), counts))
        }
        // Otherwise return a sketch_incompatible error - Purpose: Refuse kinds that cannot be binned
        _ => Err(sketch_incompatible("This sketch kind has no numeric bins", location)),
    }
}

// Define a function called sketch_cumulative_at with edges, counts and a point - Purpose: Estimate how many values lie at or below a point by linear interpolation
fn sketch_cumulative_at(edges: &[f64], counts: &[f64], point: f64) -> f64 {
    // Create a number variable called running with initial value zero - Purpose: Add up the bins below the point
    let mut running = 0.0;
    // Loop block: For each bin in order - Purpose: Walk the bins from low to high
    for index in 0..counts.len() {
        // Create the bounds low and high of the bin - Purpose: Know where the bin lies
        let (low, high) = (edges[index], edges[index + 1]);
        // Conditional block: If the point is at or above the bin then perform the following actions - Purpose: Count the whole bin
        if point >= high {
            // Add the bin count to running - Purpose: Include every value in the bin
            running += counts[index];
        // Otherwise perform the following actions - Purpose: Handle the bin that holds the point
        } else {
            // Conditional block: If the point is inside the bin then perform the following actions - Purpose: Count only part of the bin
            if point > low {
                // Add the share of the bin below the point - Purpose: Interpolate along a straight line
                running += counts[index] * (point - low) / (high - low);
            }
            // Stop the loop - Purpose: Higher bins lie above the point
            break;
        }
    }
    // Return running - Purpose: Give the caller the cumulative count
    running
}

// Define a function called sketch_rebin_to_edges with source edges, counts and target edges - Purpose: Convert a histogram to other bins, putting outside mass in the end bins
pub fn sketch_rebin_to_edges(edges: &[f64], counts: &[f64], target_edges: &[f64]) -> Vec<f64> {
    // Create a number variable called bins holding the target bin count - Purpose: Size the result
    let bins = target_edges.len() - 1;
    // Create a number variable called total holding all counted values - Purpose: Give the last cumulative value
    let total: f64 = counts.iter().sum();
    // Create a list called cumulative of zeros - Purpose: Hold the cumulative count at each target edge
    let mut cumulative = vec![0.0; bins + 1];
    // Loop block: For each interior target edge - Purpose: Interpolate the cumulative count there
    for index in 1..bins {
        // Set the cumulative value at that edge - Purpose: Measure the mass below it
        cumulative[index] = sketch_cumulative_at(edges, counts, target_edges[index]);
    }
    // Set the last cumulative value to the total - Purpose: Send mass above the range to the last bin
    cumulative[bins] = total;
    // Return the differences of neighboring cumulative values - Purpose: Give the count per target bin
    (0..bins).map(|index| (cumulative[index + 1] - cumulative[index]).max(0.0)).collect()
}

// Define a function called sketch_aligned_counts with a baseline, a candidate and a location - Purpose: Put two sketches on the same bins
pub fn sketch_aligned_counts(baseline: &DistributionSketch, candidate: &DistributionSketch, location: &str) -> GuardResult<(Vec<f64>, Vec<f64>)> {
    // Conditional block: If both sketches are categorical then perform the following actions - Purpose: Compare label by label
    if baseline.sketch_kind == SketchKind::CategoricalCounts && candidate.sketch_kind == SketchKind::CategoricalCounts {
        // Create a sorted map called baseline_map - Purpose: Fix the label order
        let mut baseline_map: BTreeMap<&str, f64> = BTreeMap::new();
        // Loop block: For each baseline label and count - Purpose: Fill the map
        for (label, count) in baseline.category_labels.iter().zip(&baseline.category_counts) {
            // Conditional block: If the label was already present then perform the following actions - Purpose: Refuse duplicate labels
            if baseline_map.insert(label.as_str(), *count as f64).is_some() {
                // Return a sketch_incompatible error - Purpose: Stop ambiguous counts
                return Err(sketch_incompatible("A category label appears twice", location));
            }
        }
        // Create a list called candidate_counts of zeros with one extra slot - Purpose: Reserve the other_labels bin
        let mut candidate_counts = vec![0.0; baseline_map.len() + 1];
        // Loop block: For each candidate label and count - Purpose: Place each count in a bin
        for (label, count) in candidate.category_labels.iter().zip(&candidate.category_counts) {
            // Create a number variable called slot holding the label position or the other_labels slot - Purpose: Send unknown labels to other_labels
            let slot = baseline_map.keys().position(|key| key == label).unwrap_or(baseline_map.len());
            // Add the count to that slot - Purpose: Accumulate the candidate shares
            candidate_counts[slot] += *count as f64;
        }
        // Create a list called baseline_counts in label order - Purpose: Match the candidate order
        let mut baseline_counts: Vec<f64> = baseline_map.values().copied().collect();
        // Add zero for other_labels - Purpose: Give the extra bin a baseline count
        baseline_counts.push(0.0);
        // Return both count lists - Purpose: Hand back the aligned counts
        return Ok((baseline_counts, candidate_counts));
    }
    // Read the baseline as edges and counts - Purpose: Use its bins as the common bins
    let (edges, baseline_counts) = sketch_histogram_parts(baseline, location)?;
    // Read the candidate as edges and counts - Purpose: Prepare to re-bin it
    let (candidate_edges, candidate_source) = sketch_histogram_parts(candidate, location)?;
    // Return the baseline counts and the re-binned candidate counts - Purpose: Hand back the aligned counts
    Ok((baseline_counts, sketch_rebin_to_edges(&candidate_edges, &candidate_source, &edges)))
}

// Define a function called sketch_merge with sketches and a location - Purpose: Add several sketches into one for a rolling baseline
pub fn sketch_merge(sketches: &[DistributionSketch], location: &str) -> GuardResult<DistributionSketch> {
    // Create a variable called merged copying the first sketch - Purpose: Use its edges as the common bins
    let mut merged = sketches[0].clone();
    // Loop block: For each later sketch - Purpose: Add it in
    for other in &sketches[1..] {
        // Conditional block: If the kinds differ then perform the following actions - Purpose: Refuse a mixed merge
        if other.sketch_kind != merged.sketch_kind {
            // Return a sketch_incompatible error - Purpose: Stop a meaningless merge
            return Err(sketch_incompatible("Sketches of different kinds cannot be merged", location));
        }
        // Conditional block: If the kind is numeric_histogram then perform the following actions - Purpose: Re-bin and add counts
        if merged.sketch_kind == SketchKind::NumericHistogram {
            // Create a list called counts as numbers - Purpose: Prepare for re-binning
            let counts: Vec<f64> = other.bin_counts.iter().map(|count| *count as f64).collect();
            // Create a list called moved holding the counts on the merged edges - Purpose: Align the bins
            let moved = sketch_rebin_to_edges(&other.bin_edges, &counts, &merged.bin_edges);
            // Loop block: For each bin and its extra count - Purpose: Add them
            for (slot, extra) in merged.bin_counts.iter_mut().zip(moved) {
                // Add the rounded extra count - Purpose: Keep counts whole numbers
                *slot += extra.round() as u64;
            }
        // Conditional block: Otherwise if the kind is categorical_counts then perform the following actions - Purpose: Add counts by label
        } else if merged.sketch_kind == SketchKind::CategoricalCounts {
            // Loop block: For each label and count - Purpose: Find or create its slot
            for (label, count) in other.category_labels.iter().zip(&other.category_counts) {
                // Conditional block: Find the label in the merged list - Purpose: Add to an existing slot or create one
                match merged.category_labels.iter().position(|known| known == label) {
                    // If found then add the count - Purpose: Combine equal labels
                    Some(slot) => merged.category_counts[slot] += count,
                    // If missing then append the label and count - Purpose: Keep labels seen only later
                    None => { merged.category_labels.push(label.clone()); merged.category_counts.push(*count); }
                }
            }
        // Otherwise perform the following actions - Purpose: Refuse kinds that cannot be merged
        } else {
            // Return a sketch_incompatible error - Purpose: Tell the user which kinds merge
            return Err(sketch_incompatible("Only histograms and category counts can be merged", location));
        }
        // Add the null counts - Purpose: Keep the missing share right
        merged.null_count += other.null_count;
        // Add the total counts - Purpose: Keep the sample count right
        merged.total_count += other.total_count;
    }
    // Return the merged sketch - Purpose: Hand back the rolling sketch
    Ok(merged)
}
