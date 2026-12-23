// Import the node types - Purpose: Build nodes from rows
use crate::data_model::{DistributionSketch, GuardNode, SketchKind, Stage};
// Import the error helpers - Purpose: Report bad rows
use crate::error_model::{error_model_new, ErrorKind, GuardResult};

// Define a function called importer_csv_list with a cell - Purpose: Read a semicolon-separated list of numbers
fn importer_csv_list<T: std::str::FromStr>(cell: &str) -> Option<Vec<T>> {
    // Return an empty list for an empty cell - Purpose: Allow unused columns
    if cell.trim().is_empty() { return Some(Vec::new()); }
    // Return the parsed list or nothing when a piece is bad - Purpose: Catch typos
    cell.split(';').map(|piece| piece.trim().parse::<T>().ok()).collect()
}

// Define a function called importer_csv_parse with text, a default stage and a location - Purpose: Read the generic summary table, one feature per row
pub fn importer_csv_parse(text: &str, default_stage: Stage, location: &str) -> GuardResult<Vec<GuardNode>> {
    // Create an iterator called lines over non-empty lines - Purpose: Skip blank lines
    let mut lines = text.lines().filter(|line| !line.trim().is_empty());
    // Create a list called header of column names - Purpose: Find columns by name
    let header: Vec<&str> = lines.next().map(|line| line.split(',').map(|cell| cell.trim()).collect()).unwrap_or_default();
    // Create an empty list called nodes - Purpose: Collect the nodes
    let mut nodes = Vec::new();
    // Loop block: For each data row - Purpose: Turn it into a node
    for (row_number, line) in lines.enumerate() {
        // Create a list called cells - Purpose: Read the values
        let cells: Vec<&str> = line.split(',').map(|cell| cell.trim()).collect();
        // Create a helper called get that reads a cell by column name - Purpose: Tolerate any column order
        let get = |name: &str| header.iter().position(|column| *column == name).and_then(|index| cells.get(index).copied()).unwrap_or("");
        // Create a helper called bad that builds the error - Purpose: Name the row
        let bad = |why: &str| error_model_new(ErrorKind::SchemaInvalid, &format!("Row {}: {}", row_number + 2, why), location, "Fix the row so that its lists and counts are numbers");
        // Create the four list cells - Purpose: Read the sketch columns
        let (edges, counts, labels, label_counts) = (importer_csv_list::<f64>(get("bin_edges")), importer_csv_list::<u64>(get("bin_counts")), get("category_labels"), importer_csv_list::<u64>(get("category_counts")));
        // Unwrap the lists or report the bad column - Purpose: Refuse typos
        let (edges, counts, label_counts) = (edges.ok_or_else(|| bad("bin_edges"))?, counts.ok_or_else(|| bad("bin_counts"))?, label_counts.ok_or_else(|| bad("category_counts"))?);
        // Create the sketch kind from the columns - Purpose: Choose the shape
        let kind = if !edges.is_empty() { SketchKind::NumericHistogram } else if !labels.is_empty() { SketchKind::CategoricalCounts } else { return Err(bad("the row has neither bin_edges nor category_labels")); };
        // Create a number variable called nulls - Purpose: Read missing values
        let nulls: u64 = get("null_count").parse().unwrap_or(0);
        // Create a number variable called total - Purpose: Default to the sum of everything
        let total: u64 = get("total_count").parse().unwrap_or(counts.iter().sum::<u64>() + label_counts.iter().sum::<u64>() + nulls);
        // Create the sketch from the columns - Purpose: Hold the statistics
        let sketch = DistributionSketch { sketch_kind: kind, bin_edges: edges, bin_counts: counts, category_labels: if labels.is_empty() { Vec::new() } else { labels.split(';').map(|piece| piece.trim().to_string()).collect() }, category_counts: label_counts, quantile_levels: Vec::new(), quantile_values: Vec::new(), distinct_precision: None, distinct_registers: None, null_count: nulls, total_count: total, minimum: None, maximum: None };
        // Create the stage from the column or the default - Purpose: Label the node
        let stage = match get("stage") { "train" => Stage::Train, "eval" => Stage::Eval, "shadow" => Stage::Shadow, "prod" => Stage::Prod, _ => default_stage };
        // Create a text variable called hash - Purpose: Read the optional hash
        let hash = get("transform_hash");
        // Add the node built from the row - Purpose: Collect it
        nodes.push(GuardNode { node_identifier: String::new(), feature_identifier: get("feature_identifier").to_string(), stage, distribution_sketch: sketch, sample_count: total, transform_hash: if hash.is_empty() { None } else { Some(hash.to_string()) }, modality: if get("modality").is_empty() { "tabular".to_string() } else { get("modality").to_string() }, owner: get("owner").to_string(), window_start: None, window_end: None, slice_identifier: if get("slice_identifier").is_empty() { None } else { Some(get("slice_identifier").to_string()) }, health_score: None });
    }
    // Return the nodes - Purpose: Hand them to the caller
    Ok(nodes)
}
