// Import the error helpers - Purpose: Report bad locations with the tool's usual error type
use crate::error_model::{error_model_new, ErrorKind, GuardResult};

// Derive copy and comparison for the platform list - Purpose: Let tests and the router compare platforms
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
// Define a list of platforms - Purpose: Name every kind of place a location can point to
pub enum Platform {
    // Add the local file system - Purpose: Serve plain paths and file: paths
    Local,
    // Add Google Cloud Storage - Purpose: Serve gs:// locations
    GoogleCloud,
    // Add Amazon Simple Storage Service - Purpose: Serve s3:// locations
    AmazonWebServices,
    // Add Azure Data Lake Storage - Purpose: Serve abfss:// locations
    MicrosoftAzure,
}

// Derive debug and comparison for the location - Purpose: Let tests compare parsed locations
#[derive(Debug, Clone, PartialEq, Eq)]
// Define a structure called Location - Purpose: Hold the platform, container and object path of one location
pub struct Location {
    // Declare the field platform - Purpose: Say which adapter serves the location
    pub platform: Platform,
    // Declare the field container - Purpose: Hold the bucket or container name, empty for local paths
    pub container: String,
    // Declare the field account - Purpose: Hold the Azure storage account name, empty for every other platform
    pub account: String,
    // Declare the field path - Purpose: Hold the object path without a trailing slash, or the plain local path
    pub path: String,
}

// Define a function called location_platform_of with a location text - Purpose: Pick the platform from the scheme alone, without validating the rest
pub fn location_platform_of(text: &str) -> Platform {
    // Conditional block: If the text starts with a cloud scheme then choose that platform - Purpose: Route before parsing
    if text.starts_with("gs://") { Platform::GoogleCloud } else if text.starts_with("s3://") { Platform::AmazonWebServices } else if text.starts_with("abfss://") { Platform::MicrosoftAzure } else { Platform::Local }
}

// Define a function called location_scheme with a platform - Purpose: Give the scheme text used to write a location back out
fn location_scheme(platform: Platform) -> &'static str {
    // Conditional block: Choose the scheme by platform - Purpose: Keep one table of schemes
    match platform {
        // If local then no scheme - Purpose: Local paths are written plainly
        Platform::Local => "",
        // If Google then gs - Purpose: Match the Specification
        Platform::GoogleCloud => "gs://",
        // If Amazon then s3 - Purpose: Match the Specification
        Platform::AmazonWebServices => "s3://",
        // If Azure then abfss - Purpose: Match the Specification
        Platform::MicrosoftAzure => "abfss://",
    }
}

// Define a function called location_bad with a text and a reason - Purpose: Build the one error every bad location form shares
fn location_bad(text: &str, reason: &str) -> crate::error_model::GuardError {
    // Return a location_unreadable error naming the location - Purpose: Never fall back to guessing what the user meant
    error_model_new(ErrorKind::LocationUnreadable, &format!("The location is not valid: {}", reason), text, "Use gs://bucket/path, s3://bucket/path, abfss://container@account.dfs.core.windows.net/path or a local path")
}

// Define a function called location_name_is_valid with a name - Purpose: Accept only letters, digits, dot, dash and underscore in bucket, container and account names
fn location_name_is_valid(name: &str) -> bool {
    // Return whether the name is not empty and has only allowed characters - Purpose: Block control characters and separators
    !name.is_empty() && name.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '.' || letter == '-' || letter == '_')
}

// Define a function called location_segment_is_safe with a segment - Purpose: Reject empty, dotted and odd segments so no path can climb out of its prefix
fn location_segment_is_safe(segment: &str) -> bool {
    // Create a lowercase copy with encoded dots decoded - Purpose: Catch percent-encoded dotted segments
    let decoded = segment.to_ascii_lowercase().replace("%2e", ".");
    // Return whether the segment is acceptable - Purpose: Refuse dotted, empty, backslash and control forms
    !segment.is_empty() && decoded != "." && decoded != ".." && !segment.chars().any(|letter| letter == '\\' || letter.is_control())
}

// Define a function called location_parse with a text - Purpose: Turn a location text into a platform, container and path or a clear error
pub fn location_parse(text: &str) -> GuardResult<Location> {
    // Create the platform from the scheme - Purpose: Decide which rules apply
    let platform = location_platform_of(text);
    // Conditional block: If the location is local then keep the plain path - Purpose: Leave local behavior exactly as before
    if platform == Platform::Local { return Ok(Location { platform, container: String::new(), account: String::new(), path: text.strip_prefix("file:").unwrap_or(text).to_string() }); }
    // Create the text after the scheme - Purpose: Split the authority from the path
    let rest = &text[location_scheme(platform).len()..];
    // Create the authority and path pieces split at the first slash - Purpose: Separate the bucket from the object path
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    // Create the container and account from the authority - Purpose: Azure carries both in the authority
    let (container, account) = if platform == Platform::MicrosoftAzure { location_azure_authority(authority, text)? } else { (authority.to_string(), String::new()) };
    // Conditional block: If the container name is not valid then refuse - Purpose: Stop odd bucket names early
    if !location_name_is_valid(&container) { return Err(location_bad(text, "the bucket or container name is missing or has unusual characters")); }
    // Create the path without trailing slashes - Purpose: Treat folder and folder/ alike
    let trimmed = path.trim_end_matches('/');
    // Conditional block: If any segment is unsafe then refuse - Purpose: Reject dotted segments, doubled slashes and control characters
    if !trimmed.is_empty() && !trimmed.split('/').all(location_segment_is_safe) { return Err(location_bad(text, "the path has an empty, dotted or unsafe segment")); }
    // Return the parsed location - Purpose: Hand the three parts to the adapter
    Ok(Location { platform, container, account, path: trimmed.to_string() })
}

// Define a function called location_azure_authority with an authority and the whole text - Purpose: Split container@account.dfs.core.windows.net into its two names
fn location_azure_authority(authority: &str, text: &str) -> GuardResult<(String, String)> {
    // Create the container and host split at the at sign - Purpose: Find the two halves
    let (container, host) = authority.split_once('@').ok_or_else(|| location_bad(text, "an abfss location must look like abfss://container@account.dfs.core.windows.net/path"))?;
    // Create the account by removing the required host suffix - Purpose: Accept only the standard Azure host form
    let account = host.strip_suffix(".dfs.core.windows.net").ok_or_else(|| location_bad(text, "the host must end with .dfs.core.windows.net"))?;
    // Conditional block: If the account name is not valid then refuse - Purpose: Stop odd account names early
    if !location_name_is_valid(account) || account.contains('.') { return Err(location_bad(text, "the storage account name is missing or has unusual characters")); }
    // Return the pair - Purpose: Hand both names to the caller
    Ok((container.to_string(), account.to_string()))
}

// Define a function called location_render with a location and an object path - Purpose: Write a full location text for an object under the same container
pub fn location_render(location: &Location, object_path: &str) -> String {
    // Create the authority text - Purpose: Azure puts the account in the host
    let authority = if location.platform == Platform::MicrosoftAzure { format!("{}@{}.dfs.core.windows.net", location.container, location.account) } else { location.container.clone() };
    // Return the full text - Purpose: Give callers a location they can read back
    format!("{}{}/{}", location_scheme(location.platform), authority, object_path)
}

// Mark the module as test only code - Purpose: Keep tests out of the release build
#[cfg(test)]
// Define the tests module - Purpose: Check location parsing with real inputs
mod tests {
    // Import everything above - Purpose: Test the real functions
    use super::*;

    // Define a helper called parsed with a text - Purpose: Shorten the tests
    fn parsed(text: &str) -> Location { location_parse(text).unwrap() }

    // Mark the next function as a test - Purpose: Let cargo run it
    #[test]
    // Define a test - Purpose: Check the three good cloud forms
    fn good_cloud_forms_parse_into_platform_container_and_path() {
        // Check the Google form - Purpose: Match the Specification
        assert_eq!(parsed("gs://bucket/a/b.json"), Location { platform: Platform::GoogleCloud, container: "bucket".into(), account: String::new(), path: "a/b.json".into() });
        // Check the Amazon form - Purpose: Match the Specification
        assert_eq!(parsed("s3://my-bucket/x/y").platform, Platform::AmazonWebServices);
        // Check the Azure form - Purpose: Match the Specification
        assert_eq!(parsed("abfss://box@acct.dfs.core.windows.net/p/q"), Location { platform: Platform::MicrosoftAzure, container: "box".into(), account: "acct".into(), path: "p/q".into() });
    }

    // Mark the next function as a test - Purpose: Let cargo run it
    #[test]
    // Define a test - Purpose: Check local forms are untouched
    fn local_forms_keep_their_plain_path() {
        // Check a plain path - Purpose: Keep old behavior
        assert_eq!(parsed("data/x.json").path, "data/x.json");
        // Check a file prefix - Purpose: Keep old behavior
        assert_eq!(parsed("file:data/x.json").path, "data/x.json");
        // Check the platform - Purpose: Keep old behavior
        assert_eq!(parsed("/tmp/x").platform, Platform::Local);
    }

    // Mark the next function as a test - Purpose: Let cargo run it
    #[test]
    // Define a test - Purpose: Check trailing slashes and empty paths
    fn trailing_slashes_are_dropped_and_empty_paths_are_allowed() {
        // Check a folder with trailing slashes - Purpose: Treat it like the folder
        assert_eq!(parsed("gs://b/folder//").path, "folder");
        // Check a bucket root with a slash - Purpose: Allow listing the root
        assert_eq!(parsed("s3://b/").path, "");
        // Check a bucket root without a slash - Purpose: Allow listing the root
        assert_eq!(parsed("s3://b").path, "");
    }

    // Mark the next function as a test - Purpose: Let cargo run it
    #[test]
    // Define a test - Purpose: Check every bad form is refused with exit code three
    fn bad_forms_and_path_traversal_are_refused() {
        // Create the list of bad forms - Purpose: Cover missing names, bad hosts and traversal
        let bad = ["gs://", "gs:///x", "s3://bu cket/x", "gs://b/../x", "gs://b/a/./b", "gs://b/a/../../c", "s3://b/%2e%2E/x", "s3://b/a//b", "s3://b/a\\b", "abfss://box/path", "abfss://box@acct.blob.core.windows.net/p", "abfss://@acct.dfs.core.windows.net/p", "abfss://box@.dfs.core.windows.net/p", "abfss://box@a.b.dfs.core.windows.net/p", "gs://b/x\ny"];
        // Loop block: For each bad form - Purpose: Check them all
        for text in bad {
            // Create the result - Purpose: Check it
            let error = location_parse(text).unwrap_err();
            // Check the kind and the named location - Purpose: Give exit code three and name the location
            assert!(error.error_kind == ErrorKind::LocationUnreadable && error.location == text, "{}", text);
        }
    }

    // Mark the next function as a test - Purpose: Let cargo run it
    #[test]
    // Define a test - Purpose: Check locations render back to their text
    fn render_round_trips_each_platform() {
        // Loop block: For each good form - Purpose: Check the round trip
        for text in ["gs://b/a/c", "s3://b/a/c", "abfss://box@acct.dfs.core.windows.net/a/c"] {
            // Check the render of the same path - Purpose: Give readable output locations
            assert_eq!(location_render(&parsed(text), "a/c"), text);
        }
    }
}
