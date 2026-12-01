//! The optional `deploy` object of a game module manifest.

use super::executable::validate_executable;
use crate::error::{coded, ErrorCode};
use anyhow::Result;
use serde::{Deserialize, Serialize};

const MAX_ARGS: usize = 32;
const MAX_ARG_BYTES: usize = 512;
const MAX_OUTPUTS: usize = 16;
const MAX_OUTPUT_BYTES: usize = 256;
const MIN_TIMEOUT_SECONDS: u64 = 1;
const MAX_TIMEOUT_SECONDS: u64 = 3600;
pub(super) const DEFAULT_TIMEOUT_SECONDS: u64 = 900;

const fn default_timeout_seconds() -> u64 {
    DEFAULT_TIMEOUT_SECONDS
}

/// The deploy tool and outputs declared by a module.
///
/// The tool runs with the user's rights over these outputs. Rust validates the
/// declaration and snapshots the outputs; it does not sandbox the tool.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DeploySpec {
    /// Game-relative `.exe` path of the deploy tool.
    tool: String,
    /// Arguments passed as separate `argv` elements, never through a shell.
    #[serde(default)]
    args: Vec<String>,
    /// Game-relative directories the tool writes.
    outputs: Vec<String>,
    /// Deadline for one run, in seconds.
    #[serde(default = "default_timeout_seconds")]
    timeout_seconds: u64,
}

impl DeploySpec {
    /// Game-relative `.exe` path of the deploy tool.
    #[must_use]
    pub fn tool(&self) -> &str {
        &self.tool
    }

    /// Arguments passed as separate `argv` elements.
    #[must_use]
    pub fn args(&self) -> &[String] {
        &self.args
    }

    /// Game-relative directories the tool writes.
    #[must_use]
    pub fn outputs(&self) -> &[String] {
        &self.outputs
    }

    /// Deadline for one run, in seconds.
    #[must_use]
    pub fn timeout_seconds(&self) -> u64 {
        self.timeout_seconds
    }

    pub(super) fn validate(&self) -> Result<()> {
        validate_executable(&self.tool, "deploy.tool", ErrorCode::DeployModuleInvalid)?;
        self.validate_args()?;
        self.validate_outputs()?;
        if !(MIN_TIMEOUT_SECONDS..=MAX_TIMEOUT_SECONDS).contains(&self.timeout_seconds) {
            return Err(invalid(format!(
                "deploy.timeout_seconds must be between {MIN_TIMEOUT_SECONDS} and \
                 {MAX_TIMEOUT_SECONDS}, not {}",
                self.timeout_seconds
            )));
        }
        Ok(())
    }

    fn validate_args(&self) -> Result<()> {
        if self.args.len() > MAX_ARGS {
            return Err(invalid(format!(
                "deploy.args has {} entries; at most {MAX_ARGS} are allowed",
                self.args.len()
            )));
        }
        for (index, arg) in self.args.iter().enumerate() {
            if arg.len() > MAX_ARG_BYTES {
                return Err(invalid(format!(
                    "deploy.args[{index}] is longer than {MAX_ARG_BYTES} bytes"
                )));
            }
            if arg.chars().any(char::is_control) {
                return Err(invalid(format!(
                    "deploy.args[{index}] must not contain control characters"
                )));
            }
        }
        Ok(())
    }

    fn validate_outputs(&self) -> Result<()> {
        if self.outputs.is_empty() {
            return Err(invalid("deploy.outputs must declare at least one output"));
        }
        if self.outputs.len() > MAX_OUTPUTS {
            return Err(invalid(format!(
                "deploy.outputs has {} entries; at most {MAX_OUTPUTS} are allowed",
                self.outputs.len()
            )));
        }
        let mut keys: Vec<String> = Vec::with_capacity(self.outputs.len());
        for (index, output) in self.outputs.iter().enumerate() {
            if output.is_empty() {
                return Err(invalid(format!(
                    "deploy.outputs[{index}] must not be empty"
                )));
            }
            if output == "." {
                return Err(invalid(format!(
                    "deploy.outputs[{index}] must name a directory below the game root"
                )));
            }
            if output.len() > MAX_OUTPUT_BYTES {
                return Err(invalid(format!(
                    "deploy.outputs[{index}] is longer than {MAX_OUTPUT_BYTES} bytes"
                )));
            }
            let normalized = crate::archive::validated_name(output).map_err(|error| {
                invalid(format!("deploy.outputs[{index}] is unsafe: {error:#}"))
            })?;
            if normalized != *output {
                return Err(invalid(format!(
                    "deploy.outputs[{index}] must be a normalized game-relative path"
                )));
            }
            let key = crate::transactions::ownership_key(output);
            for (previous_index, previous) in keys.iter().enumerate() {
                if key == *previous {
                    return Err(invalid(format!(
                        "deploy.outputs[{index}] duplicates deploy.outputs[{previous_index}]"
                    )));
                }
                if key.starts_with(&format!("{previous}/"))
                    || previous.starts_with(&format!("{key}/"))
                {
                    return Err(invalid(format!(
                        "deploy.outputs[{index}] and deploy.outputs[{previous_index}] must not \
                         be nested"
                    )));
                }
            }
            keys.push(key);
        }
        Ok(())
    }
}

pub(super) fn invalid(message: impl std::fmt::Display) -> anyhow::Error {
    coded(
        ErrorCode::DeployModuleInvalid,
        format!("DEPLOY_MODULE_INVALID: {message}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Context;

    fn spec(json: &str) -> Result<DeploySpec> {
        let spec: DeploySpec = serde_json::from_str(json).context("deploy JSON")?;
        spec.validate()?;
        Ok(spec)
    }

    fn refusal(json: &str) -> String {
        let error = spec(json).expect_err(json);
        assert_eq!(
            crate::error::code_of(&error),
            Some(ErrorCode::DeployModuleInvalid),
            "{json}: {error:#}"
        );
        format!("{error:#}")
    }

    fn deploy(outputs: &str) -> String {
        format!(r#"{{"tool":"tools/redmod/bin/redMod.exe","args":["deploy"],"outputs":{outputs}}}"#)
    }

    #[test]
    fn accepts_the_cyberpunk_deploy_and_defaults_the_timeout() {
        let cyberpunk = spec(&deploy(r#"["r6/cache/modded"]"#)).expect("valid deploy");
        assert_eq!(cyberpunk.tool(), "tools/redmod/bin/redMod.exe");
        assert_eq!(cyberpunk.args().len(), 1);
        assert_eq!(cyberpunk.args()[0], "deploy");
        assert_eq!(cyberpunk.outputs().len(), 1);
        assert_eq!(cyberpunk.outputs()[0], "r6/cache/modded");
        assert_eq!(cyberpunk.timeout_seconds(), DEFAULT_TIMEOUT_SECONDS);

        let explicit =
            spec(r#"{"tool":"Game.exe","outputs":["mods"],"args":[],"timeout_seconds":3600}"#)
                .expect("explicit timeout");
        assert_eq!(explicit.timeout_seconds(), 3600);
        assert!(explicit.args().is_empty());
    }

    #[test]
    fn refuses_a_missing_tool_or_outputs() {
        for json in [
            r#"{"outputs":["r6/cache/modded"]}"#,
            r#"{"tool":"Game.exe"}"#,
        ] {
            let error = serde_json::from_str::<DeploySpec>(json).expect_err(json);
            let message = error.to_string();
            assert!(message.contains("missing field"), "{json}: {message}");
        }
        for (json, key) in [
            (r#"{"outputs":["r6/cache/modded"]}"#, "tool"),
            (r#"{"tool":"Game.exe"}"#, "outputs"),
        ] {
            assert!(
                serde_json::from_str::<DeploySpec>(json)
                    .expect_err(json)
                    .to_string()
                    .contains(&format!("`{key}`")),
                "{json}"
            );
        }
    }

    #[test]
    fn refuses_an_empty_outputs_array() {
        let message = refusal(&deploy("[]"));
        assert!(message.contains("deploy.outputs"), "{message}");
    }

    #[test]
    fn refuses_duplicate_and_nested_outputs() {
        let mut cases = vec![
            ("r6/cache/modded", "r6/cache/modded"),
            ("r6/cache/modded", "r6/cache/modded/sub"),
            ("r6/cache/modded/sub", "r6/cache/modded"),
        ];
        #[cfg(windows)]
        cases.push(("r6/cache/modded", "R6/Cache/Modded/sub"));
        for (first, second) in cases {
            let outputs = serde_json::json!([first, second]).to_string();
            let message = refusal(&deploy(&outputs));
            assert!(message.contains("deploy.outputs"), "{message}");
        }
    }

    #[test]
    fn accepts_sibling_outputs_with_a_shared_prefix() {
        spec(&deploy(r#"["mods","mods2"]"#)).expect("siblings");
        spec(&deploy(r#"["r6/cache/modded","r6/scripts"]"#)).expect("siblings");
    }

    #[test]
    fn refuses_unsafe_outputs() {
        for output in [
            "",
            ".",
            "..",
            "/abs",
            "C:/windows",
            "r6\\cache\\modded",
            "r6/cache/modded/",
            "r6/cache/modded/../scripts",
        ] {
            let outputs = serde_json::json!([output]).to_string();
            let message = refusal(&deploy(&outputs));
            assert!(message.contains("deploy.outputs[0]"), "{output}: {message}");
        }
        let outputs = serde_json::json!(vec!["a"; 17]).to_string();
        let message = refusal(&deploy(&outputs));
        assert!(message.contains("deploy.outputs"), "{message}");
    }

    #[test]
    fn refuses_an_unusable_tool() {
        for tool in [
            "",
            "..",
            "bin/../redMod.exe",
            "C:/redmod/redMod.exe",
            "tools\\redmod\\redMod.exe",
            "tools/redmod/redMod.dll",
        ] {
            let json = serde_json::json!({"tool": tool, "outputs": ["r6/cache/modded"]});
            let message = refusal(&json.to_string());
            assert!(message.contains("deploy.tool"), "{tool}: {message}");
        }
    }

    #[test]
    fn refuses_control_characters_and_too_many_args() {
        let json = serde_json::json!({
            "tool": "Game.exe",
            "outputs": ["r6/cache/modded"],
            "args": ["a\nb"],
        });
        let message = refusal(&json.to_string());
        assert!(message.contains("deploy.args[0]"), "{message}");

        let too_long = "a".repeat(MAX_ARG_BYTES + 1);
        let json = serde_json::json!({
            "tool": "Game.exe",
            "outputs": ["r6/cache/modded"],
            "args": [too_long],
        });
        let message = refusal(&json.to_string());
        assert!(message.contains("deploy.args[0]"), "{message}");

        let json = serde_json::json!({
            "tool": "Game.exe",
            "outputs": ["r6/cache/modded"],
            "args": vec!["a"; MAX_ARGS + 1],
        });
        let message = refusal(&json.to_string());
        assert!(message.contains("deploy.args"), "{message}");
    }

    #[test]
    fn refuses_an_out_of_range_timeout() {
        for timeout_seconds in [0, MAX_TIMEOUT_SECONDS + 1] {
            let json = serde_json::json!({
                "tool": "Game.exe",
                "outputs": ["r6/cache/modded"],
                "timeout_seconds": timeout_seconds,
            });
            let message = refusal(&json.to_string());
            assert!(message.contains("deploy.timeout_seconds"), "{message}");
        }
    }
}
