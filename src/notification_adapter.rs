// Import the error helpers - Purpose: Refuse unsafe destinations
use crate::error_model::{error_model_new, ErrorKind, GuardResult};

// Define a trait called NotificationAdapter - Purpose: State the one ability the core needs to deliver an alert
pub trait NotificationAdapter {
    // Declare the ability to post a JSON body and report success or a short secret-free reason - Purpose: Keep the network at the edge
    fn notification_adapter_deliver(&self, url: &str, body: &str) -> Result<(), String>;
}

// Define a structure called HttpNotifier - Purpose: Provide the real web-call version
pub struct HttpNotifier;

// Implement NotificationAdapter for HttpNotifier - Purpose: Provide the real version
impl NotificationAdapter for HttpNotifier {
    // Define the deliver ability - Purpose: Post the body with a time limit
    fn notification_adapter_deliver(&self, url: &str, body: &str) -> Result<(), String> {
        // Create a web agent with a ten second limit - Purpose: Count a slow webhook as a failed attempt
        let agent = ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(10)).build();
        // Conditional block: Send the request and look at the answer - Purpose: Map the answer to success or a reason
        match agent.post(url).set("Content-Type", "application/json").send_string(body) {
            // If the answer is a success then return success - Purpose: Report delivery
            Ok(_) => Ok(()),
            // If the service refused then return its status code only - Purpose: Never echo the address, which may be secret
            Err(ureq::Error::Status(code, _)) => Err(format!("the service answered with status {}", code)),
            // Otherwise return a generic reason - Purpose: Never echo the address, which may be secret
            Err(_) => Err("the service could not be reached or timed out".to_string()),
        }
    }
}

// Define a function called notification_adapter_host with a url - Purpose: Pull the host name out of an address
pub fn notification_adapter_host(url: &str) -> String {
    // Create a text variable called rest without the scheme - Purpose: Isolate the authority
    let rest = url.split_once("://").map(|(_, tail)| tail).unwrap_or(url);
    // Create a text variable called authority up to the first slash - Purpose: Drop the path
    let authority = rest.split('/').next().unwrap_or("");
    // Create a text variable called without_user - Purpose: Drop any user information
    let without_user = authority.rsplit('@').next().unwrap_or(authority);
    // Return a bracketed address as it is - Purpose: Keep IPv6 hosts whole
    if let Some(inner) = without_user.strip_prefix('[') { return format!("[{}", inner.split(']').next().unwrap_or("") .to_string() + "]"); }
    // Return the host without a port - Purpose: Give the plain host name
    without_user.split(':').next().unwrap_or("").to_string()
}

// Define a function called notification_adapter_check_destination with a url and an allowed list - Purpose: Enforce HTTPS and the optional host list
pub fn notification_adapter_check_destination(url: &str, allowed_hosts: &[String]) -> GuardResult<()> {
    // Create a text variable called host - Purpose: Test it
    let host = notification_adapter_host(url);
    // Create a flag called loopback - Purpose: Allow a local webhook receiver over plain HTTP
    let loopback = host == "localhost" || host == "127.0.0.1" || host == "[::1]";
    // Conditional block: If the address is neither HTTPS nor a loopback HTTP address then perform the following actions - Purpose: Refuse unencrypted destinations
    if !(url.starts_with("https://") || loopback && url.starts_with("http://")) {
        // Return a dispatch_failed error - Purpose: Protect alert content
        return Err(error_model_new(ErrorKind::DispatchFailed, "The destination must use HTTPS", "destination", "Use an https address, or a loopback address for a local receiver"));
    }
    // Conditional block: If a host list exists and the host is not on it then perform the following actions - Purpose: Block a policy edit from reaching an unknown host
    if !allowed_hosts.is_empty() && !allowed_hosts.contains(&host) {
        // Return a dispatch_failed error - Purpose: Protect against data exfiltration
        return Err(error_model_new(ErrorKind::DispatchFailed, "The destination host is not in allowed_destination_hosts", "destination", "Add the host to allowed_destination_hosts after review"));
    }
    // Return success - Purpose: Allow the delivery
    Ok(())
}
