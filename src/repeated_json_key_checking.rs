// Import the error helpers - Purpose: Report a refusal in the same shape as every other schema error
use crate::error_model::{error_model_new, ErrorKind, GuardResult};
// Import the serde traits - Purpose: Walk a document without building any value
use serde::de::{DeserializeSeed, Deserializer, Error as DeserializeError, IgnoredAny, MapAccess, SeqAccess, Visitor};
// Import the cell type - Purpose: Remember the repeated key
use std::cell::RefCell;
// Import the set type - Purpose: Track the keys of one object
use std::collections::HashSet;
// Import the formatter type - Purpose: Write the expecting text of the visitor
use std::fmt;

// Define the most key characters printed in a message - Purpose: Never print an unbounded amount of the file
const REPEATED_JSON_KEY_CHECKING_KEY_LIMIT: usize = 80;

// Define a structure called Walker - Purpose: Visit every value of a document and remember the first repeated key
struct Walker<'a> { found: &'a RefCell<Option<String>> }

// Implement the seed trait for the walker - Purpose: Let it be handed to every nested value
impl<'de, 'a> DeserializeSeed<'de> for Walker<'a> {
    // Declare the output as nothing - Purpose: Values are discarded
    type Value = ();
    // Define a function called deserialize with a deserializer - Purpose: Start the walk at one value
    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        // Return the result of visiting whatever value is next - Purpose: Handle objects, arrays and scalars alike
        deserializer.deserialize_any(self)
    }
}

// Implement the visitor trait for the walker - Purpose: React to each kind of value
impl<'de, 'a> Visitor<'de> for Walker<'a> {
    // Declare the output as nothing - Purpose: Values are discarded
    type Value = ();
    // Define a function called expecting - Purpose: Satisfy the trait with a plain description
    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result { formatter.write_str("any JSON value") }
    // Define a function called visit_bool - Purpose: Accept true and false
    fn visit_bool<E: DeserializeError>(self, _value: bool) -> Result<(), E> { Ok(()) }
    // Define a function called visit_i64 - Purpose: Accept negative whole numbers
    fn visit_i64<E: DeserializeError>(self, _value: i64) -> Result<(), E> { Ok(()) }
    // Define a function called visit_u64 - Purpose: Accept positive whole numbers
    fn visit_u64<E: DeserializeError>(self, _value: u64) -> Result<(), E> { Ok(()) }
    // Define a function called visit_f64 - Purpose: Accept fractions
    fn visit_f64<E: DeserializeError>(self, _value: f64) -> Result<(), E> { Ok(()) }
    // Define a function called visit_str - Purpose: Accept text values
    fn visit_str<E: DeserializeError>(self, _value: &str) -> Result<(), E> { Ok(()) }
    // Define a function called visit_unit - Purpose: Accept null
    fn visit_unit<E: DeserializeError>(self) -> Result<(), E> { Ok(()) }
    // Define a function called visit_seq - Purpose: Walk every element of an array
    fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<(), A::Error> {
        // Loop block: For each element - Purpose: Objects inside arrays must be checked too
        while sequence.next_element_seed(Walker { found: self.found })?.is_some() {}
        // Return success - Purpose: No repeat in this array
        Ok(())
    }
    // Define a function called visit_map - Purpose: Check the keys of one object and walk its values
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        // Create the set of keys seen in this object only - Purpose: The same key in a different object is fine
        let mut seen: HashSet<String> = HashSet::new();
        // Loop block: For each key in order - Purpose: Compare decoded keys
        while let Some(key) = map.next_key::<String>()? {
            // Conditional block: If the key was seen before then stop with an error - Purpose: Raise the error inside the parser so it adds the line and column
            if !seen.insert(key.clone()) { *self.found.borrow_mut() = Some(key); return Err(A::Error::custom("repeated key")); }
            // Walk the value - Purpose: Nested objects and arrays must be checked too
            map.next_value_seed(Walker { found: self.found })?;
        }
        // Return success - Purpose: No repeat in this object
        Ok(())
    }
}

// Define a function called repeated_json_key_checking_find with bytes - Purpose: Return the first repeated key with its line and column, or nothing
fn repeated_json_key_checking_find(bytes: &[u8]) -> Option<(String, usize, usize)> {
    // Create the cell that will hold a repeated key - Purpose: Tell a repeat apart from malformed text
    let found = RefCell::new(None);
    // Create the parser over the bytes - Purpose: Use the same reader the tool already trusts
    let mut deserializer = serde_json::Deserializer::from_slice(bytes);
    // Walk the document - Purpose: Visit every object
    let outcome = Walker { found: &found }.deserialize(&mut deserializer);
    // Create the key or return nothing - Purpose: A walk that ended without a repeat means valid or malformed text, which the existing parser judges
    let key = found.into_inner()?;
    // Conditional block: If the walk failed for the repeat then return its position - Purpose: Report where it is
    let error = outcome.err()?;
    // Conditional block: If the text is not well formed JSON then pass it through - Purpose: Keep every malformed-input message exactly as it was
    if serde_json::from_slice::<IgnoredAny>(bytes).is_err() { return None; }
    // Return the key and its position - Purpose: Build the message
    Some((key, error.line(), error.column()))
}

// Define a function called repeated_json_key_checking_quote with a key - Purpose: Write the key as JSON text, cut to a safe length
fn repeated_json_key_checking_quote(key: &str) -> String {
    // Create the shortened key - Purpose: Never print an unbounded amount
    let shortened: String = key.chars().take(REPEATED_JSON_KEY_CHECKING_KEY_LIMIT).collect();
    // Create the quoted text - Purpose: Show special characters safely
    let quoted = serde_json::to_string(&shortened).unwrap_or_default();
    // Return the quoted key with a mark when it was cut - Purpose: Be honest about the cut
    if shortened.len() < key.len() { format!("{}... (cut)", quoted) } else { quoted }
}

// Define a function called repeated_json_key_checking_check with bytes and a location - Purpose: Refuse a document in which any object repeats a key
pub fn repeated_json_key_checking_check(bytes: &[u8], location: &str) -> GuardResult<()> {
    // Conditional block: If a repeat was found then refuse - Purpose: Never let the last value silently win
    if let Some((key, line, column)) = repeated_json_key_checking_find(bytes) {
        // Return a schema_invalid error naming the key and where it repeats - Purpose: Tell the user exactly what to fix
        return Err(error_model_new(ErrorKind::SchemaInvalid, &format!("The file repeats the key {} at line {} column {}", repeated_json_key_checking_quote(&key), line, column), location, "Remove the repeated key so that each key appears once in each object"));
    }
    // Return success - Purpose: Let the existing parser read the document
    Ok(())
}

// Define a function called repeated_json_key_checking_check_lines with bytes and a location - Purpose: Check a JSON Lines file one line at a time
pub fn repeated_json_key_checking_check_lines(bytes: &[u8], location: &str) -> GuardResult<()> {
    // Decode the text the same way the history reader does - Purpose: See the same lines the reader sees
    let text = String::from_utf8_lossy(bytes);
    // Loop block: For each line with its file line number - Purpose: Report the line of the file, not of the record
    for (index, line) in text.lines().enumerate() {
        // Conditional block: If the line holds a repeat then refuse with the file line number - Purpose: Point at the damaged record
        if let Some((key, _, column)) = repeated_json_key_checking_find(line.as_bytes()) {
            // Return a schema_invalid error - Purpose: Tell the user exactly what to fix
            return Err(error_model_new(ErrorKind::SchemaInvalid, &format!("The file repeats the key {} at line {} column {}", repeated_json_key_checking_quote(&key), index + 1, column), location, "Remove the repeated key so that each key appears once in each object"));
        }
    }
    // Return success - Purpose: Let the existing reader parse the lines
    Ok(())
}
