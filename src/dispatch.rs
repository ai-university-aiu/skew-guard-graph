// Import the clock trait - Purpose: Read time and pause between retries
use crate::clock_adapter::ClockAdapter;
// Import the severity type - Purpose: Filter routes by severity
use crate::data_model::Severity;
// Import the history trait - Purpose: Apply cooldowns across runs
use crate::history_store::HistoryStore;
// Import the notifier - Purpose: Send alerts
use crate::notification_adapter::{notification_adapter_check_destination, NotificationAdapter};
// Import the hasher - Purpose: Build per-route keys
use crate::output_format::output_format_sha256_hex;
// Import the policy types - Purpose: Read routes
use crate::policy_model::{AlertRoute, PolicyFile};
// Import the report types - Purpose: Read alerts and write results
use crate::report_model::{DeliveryResult, GuardAlert};
// Import the secret trait - Purpose: Resolve destinations
use crate::secret_adapter::SecretAdapter;
// Import the JSON macro and value - Purpose: Build payloads
use serde_json::{json, Value};
// Import the sorted map - Purpose: Remember sends within one run
use std::collections::BTreeMap;

// Define a structure called DispatchContext - Purpose: Pass the boundaries and settings of one dispatch in one value
pub struct DispatchContext<'a> {
    // Declare the field policy - Purpose: Read routes and allowed hosts
    pub policy: &'a PolicyFile,
    // Declare the field secrets - Purpose: Resolve destination references
    pub secrets: &'a dyn SecretAdapter,
    // Declare the field notifier - Purpose: Send payloads
    pub notifier: &'a dyn NotificationAdapter,
    // Declare the field clock - Purpose: Read time and pause
    pub clock: &'a dyn ClockAdapter,
    // Declare the field history - Purpose: Remember sends across runs
    pub history: Option<&'a mut dyn HistoryStore>,
    // Declare the field dry_run - Purpose: Build payloads without sending
    pub dry_run: bool,
}

// Define a function called dispatch_severity_word with a severity - Purpose: Give the lowercase word for a severity
fn dispatch_severity_word(severity: Severity) -> &'static str {
    // Return the matching word - Purpose: Use one spelling everywhere
    match severity { Severity::Info => "info", Severity::Warn => "warn", Severity::Critical => "critical" }
}

// Define a function called dispatch_build_payload with a channel and an alert - Purpose: Build the body for one channel without any secret in it
pub fn dispatch_build_payload(channel: &str, alert: &GuardAlert) -> Value {
    // Create a list called models of affected model names - Purpose: Say who is hurt
    let models: Vec<&str> = alert.blast_radius.iter().map(|model| model.model_identifier.as_str()).collect();
    // Create a text variable called line - Purpose: Give a readable message
    let line = format!("[{}] {} Recommended action: {}. Affected models: {}.", dispatch_severity_word(alert.severity), alert.explanation, alert.recommended_action, if models.is_empty() { "none listed".to_string() } else { models.join(", ") });
    // Conditional block: Choose by channel - Purpose: Match each service's format
    match channel {
        // If slack then return a text message - Purpose: Fit an incoming webhook
        "slack" => json!({"text": line}),
        // If pagerduty then return an events payload without the routing key - Purpose: Fit the events interface
        "pagerduty" => json!({"event_action": "trigger", "dedup_key": alert.deduplication_key, "payload": {"summary": line, "source": "skew_guard_graph", "severity": if alert.severity == Severity::Critical { "critical" } else if alert.severity == Severity::Warn { "warning" } else { "info" }, "custom_details": {"feature": alert.feature_identifier, "metric": alert.metric, "observed_value": alert.observed_value, "reason_code": alert.reason_code}}}),
        // If github_checks then return a check run body - Purpose: Fit the checks interface
        "github_checks" => json!({"name": "skew_guard_graph", "status": "completed", "conclusion": if alert.severity == Severity::Critical { "failure" } else { "neutral" }, "output": {"title": format!("Feature skew: {}", alert.feature_identifier), "summary": line}}),
        // Otherwise return the alert itself - Purpose: Serve generic webhooks
        _ => serde_json::to_value(alert).unwrap_or(Value::Null),
    }
}

// Define a function called dispatch_deliver with a route, a payload and the context - Purpose: Resolve the secret and send with up to three attempts
fn dispatch_deliver(route: &AlertRoute, payload: &Value, context: &DispatchContext) -> (String, u32, String) {
    // Resolve the destination secret or fail without echoing any value - Purpose: Keep secrets out of results
    let Ok(secret) = context.secrets.secret_adapter_resolve(&route.destination_reference) else { return ("failed".to_string(), 0, format!("The secret reference {} could not be resolved", route.destination_reference)); };
    // Create the address and body, adding the routing key for pagerduty - Purpose: Fit each channel
    let (url, body) = if route.channel == "pagerduty" { let mut full = payload.clone(); full["routing_key"] = Value::String(secret); ("https://events.pagerduty.com/v2/enqueue".to_string(), full) } else { (secret, payload.clone()) };
    // Refuse unsafe destinations - Purpose: Enforce HTTPS and the host list
    if let Err(error) = notification_adapter_check_destination(&url, &context.policy.allowed_destination_hosts) { return ("failed".to_string(), 0, error.message); }
    // Create a text variable called reason - Purpose: Remember the last failure
    let mut reason = String::new();
    // Loop block: For each of three attempts - Purpose: Retry with growing delays
    for attempt in 1..=3u32 {
        // Conditional block: Try to deliver - Purpose: Learn the outcome
        match context.notifier.notification_adapter_deliver(&url, &body.to_string()) {
            // If delivered then return sent - Purpose: Stop retrying
            Ok(()) => return ("sent".to_string(), attempt, "delivered".to_string()),
            // If failed then remember why - Purpose: Report it if all attempts fail
            Err(why) => reason = why,
        }
        // Pause one second, then two, between attempts - Purpose: Give the service time to recover
        if attempt < 3 { context.clock.clock_adapter_pause_milliseconds(1000 * 2u64.pow(attempt - 1)); }
    }
    // Return failed with the reason - Purpose: Let the caller set exit code four
    ("failed".to_string(), 3, format!("Delivery failed after 3 attempts: {}", reason))
}

// Define a function called dispatch_send_alerts with alerts and a context - Purpose: Route, deduplicate, retry and record deliveries
pub fn dispatch_send_alerts(alerts: &[GuardAlert], context: &mut DispatchContext) -> (Vec<DeliveryResult>, bool) {
    // Create an empty list called results - Purpose: Collect outcomes
    let mut results: Vec<DeliveryResult> = Vec::new();
    // Create a flag called failed - Purpose: Tell the caller to exit with four
    let mut failed = false;
    // Create an empty map called sent_here - Purpose: Apply cooldowns inside one run
    let mut sent_here: BTreeMap<String, i64> = BTreeMap::new();
    // Create a copy of the routes - Purpose: Loop while borrowing the context
    let routes = context.policy.alert_routes.clone();
    // Loop block: For each alert in report order - Purpose: Keep results deterministic
    for alert in alerts {
        // Loop block: For each route whose severity and owner filters match - Purpose: Send only where wanted
        for route in routes.iter().filter(|route| alert.severity >= route.minimum_severity && route.owner_filter.as_ref().is_none_or(|owner| *owner == alert.owner)) {
            // Create a text variable called key - Purpose: Deduplicate per route
            let key = output_format_sha256_hex(format!("{}|{}", alert.deduplication_key, route.route_identifier).as_bytes());
            // Create a number variable called now - Purpose: Test the cooldown
            let now = context.clock.clock_adapter_now_seconds();
            // Create an optional number called last for the previous send - Purpose: Find repeats
            let last = sent_here.get(&key).copied().or_else(|| context.history.as_ref().and_then(|store| store.history_store_last_sent(&key).ok().flatten()));
            // Create a flag called skip - Purpose: Respect cooldown_seconds
            let skip = last.is_some_and(|time| now - time < route.cooldown_seconds as i64);
            // Create the payload - Purpose: Fit the channel
            let payload = dispatch_build_payload(&route.channel, alert);
            // Create the status, attempts and message - Purpose: Decide what happens
            let (status, attempts, message) = if skip { ("skipped_duplicate".to_string(), 0, "The same alert was sent within the cooldown".to_string()) } else if context.dry_run { ("dry_run".to_string(), 0, "Dry run: nothing was sent".to_string()) } else { dispatch_deliver(route, &payload, context) };
            // Record a successful send - Purpose: Start the cooldown
            if status == "sent" { sent_here.insert(key.clone(), now); if let Some(store) = context.history.as_mut() { let _ = store.history_store_record_alert(&key, now); } }
            // Raise the failure flag when delivery failed - Purpose: Set exit code four
            failed |= status == "failed";
            // Add the result - Purpose: Report the outcome
            results.push(DeliveryResult { alert_identifier: alert.alert_identifier.clone(), route_identifier: route.route_identifier.clone(), channel: route.channel.clone(), status: status.clone(), attempts, message, payload: if context.dry_run || status == "skipped_duplicate" { Some(payload) } else { None } });
        }
    }
    // Return the results and the flag - Purpose: Hand them to the caller
    (results, failed)
}
