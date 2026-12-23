// Import the graph types - Purpose: Pick baseline nodes
use crate::data_model::{BaselineMode, GuardGraph, GuardNode, Stage};
// Import the result alias - Purpose: Pass errors upward
use crate::error_model::GuardResult;
// Import the history trait - Purpose: Read and record windows
use crate::history_store::{HistoryStore, WindowRecord};
// Import the metric order - Purpose: Find each feature's window count
use crate::metric::METRIC_ORDER;
// Import the policy matcher - Purpose: Read rolling_window_count
use crate::policy::policy_find_matching;
// Import the policy type - Purpose: Read policies
use crate::policy_model::PolicyFile;
// Import the scorer - Purpose: Judge the window
use crate::pre_promotion_gate::pre_promotion_gate_evaluate_sets;
// Import the finding type - Purpose: Return findings
use crate::report_model::FeatureFinding;
// Import the merge - Purpose: Build rolling sketches
use crate::sketch::sketch_merge;
// Import the sorted map - Purpose: Hold rolling nodes by feature
use std::collections::BTreeMap;

// Define a function called runtime_evaluation_window_count with the policy and a feature - Purpose: Find how many earlier windows the feature's policies want
fn runtime_evaluation_window_count(policy: &PolicyFile, feature: &str) -> GuardResult<Option<usize>> {
    // Create an optional number called wanted - Purpose: Remember the largest request
    let mut wanted: Option<usize> = None;
    // Loop block: For each metric - Purpose: Read its policy
    for metric in METRIC_ORDER {
        // Conditional block: If a policy applies then perform the following actions - Purpose: Read its mode
        if let Some(item) = policy_find_matching(policy, feature, metric)? {
            // Raise wanted for rolling and both modes - Purpose: Use the largest window count
            if item.baseline_mode != BaselineMode::FixedTraining { wanted = Some(wanted.unwrap_or(0).max(item.rolling_window_count as usize)); }
        }
    }
    // Return the count or nothing - Purpose: Hand it to the caller
    Ok(wanted)
}

// Define a function called runtime_evaluation_run with history, a graph, the window nodes, a window identifier, the policy and the current time - Purpose: Judge a production window against fixed and rolling baselines and record it
pub fn runtime_evaluation_run(history: &mut dyn HistoryStore, graph: &GuardGraph, window_nodes: &[GuardNode], window_identifier: &str, policy: &PolicyFile, current_time: i64) -> GuardResult<Vec<FeatureFinding>> {
    // Create a list called baseline of the training nodes - Purpose: Use them as the fixed baseline
    let baseline: Vec<GuardNode> = graph.nodes.iter().filter(|node| node.stage == Stage::Train).cloned().collect();
    // Create an empty sorted map called rolling - Purpose: Hold rolling nodes by feature
    let mut rolling: BTreeMap<String, GuardNode> = BTreeMap::new();
    // Loop block: For each node of the window - Purpose: Build its rolling baseline when wanted
    for node in window_nodes {
        // Read the wanted window count or skip - Purpose: Skip fixed-only features
        let Some(count) = runtime_evaluation_window_count(policy, &node.feature_identifier)? else { continue; };
        // Create a list called earlier of earlier windows - Purpose: Read history
        let earlier = history.history_store_last_windows(&node.feature_identifier, count, window_identifier)?;
        // Skip when fewer windows exist than wanted - Purpose: Report insufficient_data instead of guessing
        if earlier.len() < count { continue; }
        // Create a list called sketches - Purpose: Merge them
        let sketches: Vec<_> = earlier.iter().map(|item| item.distribution_sketch.clone()).collect();
        // Create a copy of the newest earlier node - Purpose: Carry its labels and hash
        let mut merged = earlier[earlier.len() - 1].clone();
        // Replace its sketch with the merged one - Purpose: Form the rolling baseline
        merged.distribution_sketch = sketch_merge(&sketches, &format!("history of {}", node.feature_identifier))?;
        // Update the sample count - Purpose: Keep the node consistent
        merged.sample_count = merged.distribution_sketch.total_count;
        // Store the rolling node - Purpose: Hand it to the gate
        rolling.insert(node.feature_identifier.clone(), merged);
    }
    // Create the findings - Purpose: Judge every feature
    let findings = pre_promotion_gate_evaluate_sets(&baseline, window_nodes, &rolling, policy, current_time)?;
    // Conditional block: If the window is not yet recorded then perform the following actions - Purpose: Record each window once
    if !history.history_store_has_window(window_identifier)? {
        // Create a list called records - Purpose: Prepare the lines
        let records: Vec<WindowRecord> = window_nodes.iter().map(|node| WindowRecord { window_identifier: window_identifier.to_string(), node: node.clone() }).collect();
        // Append them - Purpose: Make the window available to later rolling baselines
        history.history_store_append_window(&records)?;
    }
    // Return the findings - Purpose: Hand them to the caller
    Ok(findings)
}
