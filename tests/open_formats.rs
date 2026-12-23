// Import the process runner - Purpose: Call optional outside tools to check open formats
use std::process::Command;

// Define a helper called fixture that builds a fixture path - Purpose: Find the files
fn fixture(name: &str) -> String { format!("{}/conformance/{}", env!("CARGO_MANIFEST_DIR"), name) }

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check the SARIF shape structurally, without the official schema
fn sarif_output_has_the_required_sarif_2_1_0_structure() {
    // Read the recorded SARIF file - Purpose: Inspect it
    let text = std::fs::read_to_string(fixture("fixture_render_sarif/expected_output.txt")).unwrap();
    // Parse it - Purpose: Walk it
    let sarif: serde_json::Value = serde_json::from_str(&text).unwrap();
    // Check the version - Purpose: Match the standard
    assert_eq!(sarif["version"], "2.1.0");
    // Create the list of results - Purpose: Check each
    let results = sarif["runs"][0]["results"].as_array().unwrap();
    // Check one result for the one breached feature - Purpose: Match the report
    assert_eq!(results.len(), 1);
    // Check the required parts of a result - Purpose: Match the standard
    assert!(results[0]["ruleId"].is_string() && results[0]["level"] == "error" && results[0]["message"]["text"].is_string());
    // Check that the feature name is the artifact location - Purpose: Match the Specification
    assert_eq!(results[0]["locations"][0]["physicalLocation"]["artifactLocation"]["uri"], "income");
    // Check the tool name - Purpose: Match the standard
    assert!(sarif["runs"][0]["tool"]["driver"]["name"].is_string());
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check that DOT files parse, skipping honestly when Graphviz is absent
fn dot_output_parses_with_the_graphviz_dot_program_when_it_is_installed() {
    // Start Graphviz or skip the test - Purpose: Never fail on a missing optional tool
    let Ok(mut child) = Command::new("dot").arg("-Tplain").stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped()).spawn() else { eprintln!("dot is not installed, so the parse check was skipped"); return; };
    // Import the write trait - Purpose: Send the file to dot
    use std::io::Write;
    // Read the recorded DOT file - Purpose: Parse it
    let text = std::fs::read(fixture("fixture_render_report/expected_output.txt")).unwrap();
    // Send it to dot - Purpose: Parse it
    child.stdin.take().unwrap().write_all(&text).unwrap();
    // Wait for dot - Purpose: Read its verdict
    let output = child.wait_with_output().unwrap();
    // Check dot accepted the file - Purpose: Match the acceptance criterion
    assert!(output.status.success(), "dot said: {}", String::from_utf8_lossy(&output.stderr));
}

// Mark the next function as a test - Purpose: Let cargo run it
#[test]
// Define a test - Purpose: Check outputs against the published schemas, skipping honestly when the checker is absent
fn recorded_outputs_conform_to_the_published_json_schemas_when_python_jsonschema_is_installed() {
    // Create the checking script as text - Purpose: Run it with Python when available
    let script = "import json,sys,glob,os\ntry:\n    import jsonschema\nexcept Exception:\n    print('SKIPPED'); sys.exit(0)\nroot=sys.argv[1]\nbad=0\nfor name,schema in [('guard_report','guard_report'),('guard_graph','guard_graph'),('policy_file','policy_file'),('shadow_observation_batch','shadow_observation_batch'),('error_report','error_report')]:\n    s=json.load(open(root+'/schemas/'+schema+'.schema.json'))\n    for f in glob.glob(root+'/conformance/*/*.json')+glob.glob(root+'/conformance/*/expected_*.txt'):\n        if 'missing_owner' in f:\n            continue\n        try:\n            d=json.loads(open(f).read().strip().splitlines()[0] if f.endswith('error.txt') or 'expected_error' in f else open(f).read())\n        except Exception:\n            continue\n        if isinstance(d,dict) and (d.get('schema_name')==name or (name=='error_report' and 'error_kind' in d)):\n            try:\n                jsonschema.validate(d,s)\n            except Exception as e:\n                print('INVALID',f,str(e)[:200]); bad+=1\nprint('BAD',bad)\n";
    // Run the script - Purpose: Validate the outputs
    let output = Command::new("python3").args(["-I", "-c", script, env!("CARGO_MANIFEST_DIR")]).output();
    // Skip when Python is missing - Purpose: Never fail on a missing optional tool
    let Ok(output) = output else { eprintln!("python3 is not installed, so the schema check was skipped"); return; };
    // Create the script output text - Purpose: Read the verdict
    let text = String::from_utf8_lossy(&output.stdout).to_string();
    // Check that nothing was invalid or that the check was skipped - Purpose: Prove the schemas match the real outputs
    assert!(text.contains("SKIPPED") || text.trim_end().ends_with("BAD 0"), "schema check said: {}", text);
}
