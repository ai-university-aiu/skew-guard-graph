// Import the graph and metric types - Purpose: Match policies to features
use crate::data_model::{GuardGraph, PolicyMetric};
// Import the error helpers - Purpose: Report policy faults
use crate::error_model::{error_model_from_json, error_model_new, ErrorKind, GuardError, GuardResult};
// Import the repeated key checker - Purpose: Refuse a repeated key before parsing
use crate::repeated_json_key_checking::repeated_json_key_checking_check;
// Import the metric helpers - Purpose: Name metrics in messages
use crate::metric::{metric_name, METRIC_ORDER};
// Import the policy types - Purpose: Read policies
use crate::policy_model::{PolicyFile, ThresholdPolicy};
// Import the time parser - Purpose: Find waivers about to expire
use crate::time_stamp::time_stamp_parse;
// Import the waiver judge - Purpose: Validate waivers
use crate::waiver::{waiver_problem, waiver_status, WaiverStatus};

// Define a function called policy_load with bytes and a location - Purpose: Read a policy file and check its schema name
pub fn policy_load(bytes: &[u8], location: &str) -> GuardResult<PolicyFile> {
    // Refuse a repeated key first - Purpose: Never let the last value silently win
    repeated_json_key_checking_check(bytes, location)?;
    // Parse the bytes as a policy file - Purpose: Reject malformed JSON with schema_invalid
    let policy: PolicyFile = serde_json::from_slice(bytes).map_err(|error| error_model_from_json(&error, location))?;
    // Conditional block: If the schema name is wrong then perform the following actions - Purpose: Refuse files this tool does not understand
    if policy.schema_name != "policy_file" {
        // Return a schema_invalid error - Purpose: Tell the user what to fix
        return Err(error_model_new(ErrorKind::SchemaInvalid, "schema_name must be policy_file", location, "Use a file written for the policy_file schema"));
    }
    // Return the policy - Purpose: Hand the file to the caller
    Ok(policy)
}

// Define a function called policy_pattern_matches with a pattern and a feature - Purpose: Test an exact name or a one-star pattern
pub fn policy_pattern_matches(pattern: &str, feature_identifier: &str) -> bool {
    // Conditional block: If the pattern starts with a star then perform the following actions - Purpose: Match by suffix
    if let Some(rest) = pattern.strip_prefix('*') {
        // Return whether the feature ends with the rest - Purpose: Apply the suffix rule
        return feature_identifier.ends_with(rest);
    }
    // Conditional block: If the pattern ends with a star then perform the following actions - Purpose: Match by prefix
    if let Some(rest) = pattern.strip_suffix('*') {
        // Return whether the feature starts with the rest - Purpose: Apply the prefix rule
        return feature_identifier.starts_with(rest);
    }
    // Return whether the two names are equal - Purpose: Apply the exact rule
    pattern == feature_identifier
}

// Define a function called policy_specificity with a pattern - Purpose: Rank exact names above star patterns, then longer above shorter
fn policy_specificity(pattern: &str) -> (u8, usize) {
    // Return a rank of one for star patterns and two for exact names with the literal length - Purpose: Let the most specific policy win
    if pattern.contains('*') { (1, pattern.len() - 1) } else { (2, pattern.len()) }
}

// Define a function called policy_find_matching with a policy file, a feature and a metric - Purpose: Pick the one policy that governs a feature and metric
pub fn policy_find_matching(policy: &PolicyFile, feature_identifier: &str, metric: PolicyMetric) -> GuardResult<Option<ThresholdPolicy>> {
    // Create a list called matches of policies for this metric whose pattern fits - Purpose: Gather the candidates
    let mut matches: Vec<&ThresholdPolicy> = policy.policies.iter().filter(|candidate| candidate.metric == metric && policy_pattern_matches(&candidate.feature_pattern, feature_identifier)).collect();
    // Conditional block: If nothing matches then perform the following actions - Purpose: Fall back to the default policy
    if matches.is_empty() {
        // Create a variable called default holding the default for the metric - Purpose: Find the fallback
        let default = match metric { PolicyMetric::Psi => &policy.defaults.psi, PolicyMetric::LInf => &policy.defaults.l_inf, PolicyMetric::KlDiv => &policy.defaults.kl_div, PolicyMetric::NullRate => &policy.defaults.null_rate };
        // Return the default policy or nothing - Purpose: Let the caller decide about unmatched features
        return Ok(default.clone());
    }
    // Sort matches with the most specific first - Purpose: Prefer exact names, then longer patterns
    matches.sort_by_key(|item| std::cmp::Reverse(policy_specificity(&item.feature_pattern)));
    // Conditional block: If the first two tie then perform the following actions - Purpose: Refuse to guess between equals
    if matches.len() > 1 && policy_specificity(&matches[0].feature_pattern) == policy_specificity(&matches[1].feature_pattern) {
        // Return a policy_ambiguous error naming both policies - Purpose: Tell the owner which two to fix
        return Err(error_model_new(ErrorKind::PolicyAmbiguous, &format!("Policies {} and {} tie for feature {} and metric {}", matches[0].policy_identifier, matches[1].policy_identifier, feature_identifier, metric_name(metric)), "policies", "Make one pattern more specific or remove a duplicate"));
    }
    // Return the best match - Purpose: Hand the governing policy to the caller
    Ok(Some(matches[0].clone()))
}

// Define a function called policy_unmatched_level with a policy file - Purpose: Say how to treat features no policy covers
pub fn policy_unmatched_level(policy: &PolicyFile) -> String {
    // Return the configured level or the default warn - Purpose: Follow the Specification default
    policy.defaults.unmatched_feature_level.clone().unwrap_or_else(|| "warn".to_string())
}

// Define a function called policy_check_one with a threshold policy and a problem list - Purpose: Check the rules of one threshold policy
fn policy_check_one(policy: &ThresholdPolicy, problems: &mut Vec<GuardError>) {
    // Create a text variable called location - Purpose: Point at the policy in messages
    let location = format!("policies/{}", policy.policy_identifier);
    // Create a number variable called stars counting stars in the pattern - Purpose: Enforce at most one star
    let stars = policy.feature_pattern.matches('*').count();
    // Create a flag called star_at_edge - Purpose: Allow a star only at the start or end
    let star_at_edge = stars == 0 || (stars == 1 && (policy.feature_pattern.starts_with('*') || policy.feature_pattern.ends_with('*')));
    // Create a list called bad of condition and message pairs - Purpose: Test every rule in one place
    let bad = [(!star_at_edge || policy.feature_pattern.is_empty(), "feature_pattern must be a name or a name with one star at the start or the end"), (policy.fail_threshold < policy.warn_threshold, "fail_threshold must not be smaller than warn_threshold"), (!policy.warn_threshold.is_finite() || !policy.fail_threshold.is_finite() || policy.warn_threshold < 0.0, "thresholds must be finite and not negative"), (policy.rolling_window_count == 0, "rolling_window_count must be at least one")];
    // Loop block: For each rule - Purpose: Report every broken rule
    for (broken, message) in bad {
        // Conditional block: If the rule is broken then perform the following actions - Purpose: Add a problem
        if broken {
            // Add a policy_invalid problem - Purpose: Tell the owner what to fix
            problems.push(error_model_new(ErrorKind::PolicyInvalid, message, &location, "Edit the policy file and run validate_policy again"));
        }
    }
}

// Define a function called policy_validate_structure with a policy file and an optional graph - Purpose: Collect every problem except waiver problems
pub fn policy_validate_structure(policy: &PolicyFile, graph: Option<&GuardGraph>) -> Vec<GuardError> {
    // Create an empty list called problems - Purpose: Gather the findings
    let mut problems: Vec<GuardError> = Vec::new();
    // Create a list called defaults of the four default policies - Purpose: Validate them like the rest
    let defaults = [&policy.defaults.psi, &policy.defaults.l_inf, &policy.defaults.kl_div, &policy.defaults.null_rate];
    // Check every listed and default policy - Purpose: Apply the same rules to both
    policy.policies.iter().chain(defaults.iter().filter_map(|item| item.as_ref())).for_each(|item| policy_check_one(item, &mut problems));
    // Loop block: For each metric - Purpose: Look for duplicate patterns per metric
    for metric in METRIC_ORDER {
        // Create an empty list called seen - Purpose: Remember patterns already used
        let mut seen: Vec<&str> = Vec::new();
        // Loop block: For each policy of this metric - Purpose: Compare patterns
        for item in policy.policies.iter().filter(|item| item.metric == metric) {
            // Conditional block: If the pattern was already used then perform the following actions - Purpose: Report an ambiguity
            if seen.contains(&item.feature_pattern.as_str()) {
                // Add a policy_ambiguous problem - Purpose: Tell the owner which pattern repeats
                problems.push(error_model_new(ErrorKind::PolicyAmbiguous, &format!("Two {} policies use the pattern {}", metric_name(metric), item.feature_pattern), &format!("policies/{}", item.policy_identifier), "Remove or change one of the two policies"));
            }
            // Remember the pattern - Purpose: Catch later repeats
            seen.push(item.feature_pattern.as_str());
        }
    }
    // Check the alert routes - Purpose: Keep secrets as references only
    policy_check_routes(policy, &mut problems);
    // Conditional block: If a graph was given then perform the following actions - Purpose: Report patterns that match nothing
    if let Some(graph) = graph {
        // Check every pattern against the graph features - Purpose: Find graph rot
        policy_check_patterns(policy, graph, &mut problems);
    }
    // Return the problems - Purpose: Give the caller the full list
    problems
}

// Define a function called policy_validate with a policy file, an optional graph, the current time and a gate flag - Purpose: Collect every problem, or for the gate only the ones that must stop it
pub fn policy_validate(policy: &PolicyFile, graph: Option<&GuardGraph>, current_time: i64, gate_only: bool) -> Vec<GuardError> {
    // Create a list called problems from the structural checks - Purpose: Start with the shared rules
    let mut problems = policy_validate_structure(policy, graph);
    // Loop block: For each waiver - Purpose: Check owners, expiries and lives
    for waiver in &policy.waivers {
        // Create a variable called status - Purpose: Judge the waiver
        let status = waiver_status(waiver, policy.maximum_waiver_days, current_time);
        // Skip long waivers at the gate - Purpose: Treat them as expired and report waiver_expired instead
        if gate_only && status == WaiverStatus::TooLong { continue; }
        // Add the waiver problem when there is one - Purpose: Report waiver_invalid
        problems.extend(waiver_problem(waiver, &status));
    }
    // Return the problems - Purpose: Give the caller the full list
    problems
}

// Define a function called policy_check_routes with a policy file and a problem list - Purpose: Check channels and secret references
fn policy_check_routes(policy: &PolicyFile, problems: &mut Vec<GuardError>) {
    // Create a list called forms of the allowed secret reference prefixes - Purpose: Accept references and never raw secrets
    let forms = ["environment:", "file:", "google-secret-manager://", "aws-secrets-manager://", "azure-key-vault://"];
    // Loop block: For each alert route - Purpose: Check each one
    for route in &policy.alert_routes {
        // Create a text variable called location - Purpose: Point at the route
        let location = format!("alert_routes/{}", route.route_identifier);
        // Conditional block: If the channel is unknown then perform the following actions - Purpose: Refuse unsupported channels
        if !["slack", "pagerduty", "github_checks", "webhook"].contains(&route.channel.as_str()) {
            // Add a policy_invalid problem - Purpose: Name the fix
            problems.push(error_model_new(ErrorKind::PolicyInvalid, "channel must be slack, pagerduty, github_checks or webhook", &location, "Pick one of the four channels"));
        }
        // Conditional block: If the destination is not a secret reference then perform the following actions - Purpose: Keep secrets out of the policy file
        if !forms.iter().any(|form| route.destination_reference.starts_with(form)) {
            // Add a policy_invalid problem - Purpose: Protect secrets
            problems.push(error_model_new(ErrorKind::PolicyInvalid, "destination_reference must be a secret reference such as environment:NAME", &location, "Replace the value with a reference; never store the secret itself"));
        }
    }
    // Create a list called known of the allowed unmatched levels - Purpose: Validate the unmatched setting
    let known = ["ignore", "warn", "fail"];
    // Conditional block: If the unmatched level is unknown then perform the following actions - Purpose: Refuse a bad setting
    if !known.contains(&policy_unmatched_level(policy).as_str()) {
        // Add a policy_invalid problem - Purpose: Name the fix
        problems.push(error_model_new(ErrorKind::PolicyInvalid, "unmatched_feature_level must be ignore, warn or fail", "defaults", "Use one of the three words"));
    }
}

// Define a function called policy_check_patterns with a policy file, a graph and a problem list - Purpose: Report every pattern that matches no feature
fn policy_check_patterns(policy: &PolicyFile, graph: &GuardGraph, problems: &mut Vec<GuardError>) {
    // Loop block: For each policy - Purpose: Test its pattern
    for item in &policy.policies {
        // Conditional block: If no node matches then perform the following actions - Purpose: Find stale patterns
        if !graph.nodes.iter().any(|node| policy_pattern_matches(&item.feature_pattern, &node.feature_identifier)) {
            // Add a policy_invalid problem - Purpose: Report graph rot
            problems.push(error_model_new(ErrorKind::PolicyInvalid, &format!("Pattern {} matches no feature in the graph", item.feature_pattern), &format!("policies/{}", item.policy_identifier), "Remove the policy or fix the pattern"));
        }
    }
}

// Define a function called policy_expiring_warnings with a policy file and the current time - Purpose: Warn about waivers that expire within fourteen days
pub fn policy_expiring_warnings(policy: &PolicyFile, current_time: i64) -> Vec<String> {
    // Create an empty list called warnings - Purpose: Collect the messages
    let mut warnings = Vec::new();
    // Loop block: For each waiver - Purpose: Check its expiry
    for waiver in &policy.waivers {
        // Create a variable called status - Purpose: Skip waivers already ended or invalid
        let status = waiver_status(waiver, policy.maximum_waiver_days, current_time);
        // Create an optional number called expires - Purpose: Measure the time left
        let expires = waiver.expires_at.as_deref().and_then(time_stamp_parse);
        // Conditional block: If the waiver is active and has an expiry then perform the following actions - Purpose: Warn only about live waivers
        if let (WaiverStatus::Active, Some(seconds)) = (status, expires) {
            // Conditional block: If fewer than fourteen days remain then perform the following actions - Purpose: Give owners time to renew
            if seconds - current_time <= 14 * 86400 {
                // Add a warning - Purpose: Prompt renewal
                warnings.push(format!("Waiver {} expires within fourteen days", waiver.waiver_identifier));
            }
        }
    }
    // Return the warnings - Purpose: Hand them to the caller
    warnings
}
