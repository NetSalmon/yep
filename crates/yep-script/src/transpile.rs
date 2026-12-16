use std::path::Path;

use oxc::allocator::Allocator;
use oxc::codegen::Codegen;
use oxc::parser::Parser;
use oxc::semantic::SemanticBuilder;
use oxc::span::SourceType;
use oxc::transformer::{TransformOptions, Transformer};

use crate::{Result, ScriptError};

/// Transpile TypeScript source into standard ES module JavaScript in pure Rust via OXC.
pub fn transpile_ts(path: &Path, source: &str) -> Result<String> {
    let source_type = SourceType::from_path(path).unwrap_or_else(|_| SourceType::ts());
    if !source_type.is_typescript() {
        return Ok(source.to_string());
    }

    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, source, source_type).parse();
    if !parsed.diagnostics.is_empty() {
        let message = parsed
            .diagnostics
            .iter()
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
            .join("\n");
        return Err(ScriptError::Transpile {
            path: path.display().to_string(),
            message,
        });
    }

    let mut program = parsed.program;
    let semantic = SemanticBuilder::new().build(&program);
    if !semantic.diagnostics.is_empty() {
        let message = semantic
            .diagnostics
            .iter()
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
            .join("\n");
        return Err(ScriptError::Transpile {
            path: path.display().to_string(),
            message,
        });
    }

    let scoping = semantic.semantic.into_scoping();
    let transform_ret = Transformer::new(&allocator, path, &TransformOptions::default())
        .build_with_scoping(scoping, &mut program);

    if !transform_ret.diagnostics.is_empty() {
        let message = transform_ret
            .diagnostics
            .iter()
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
            .join("\n");
        return Err(ScriptError::Transpile {
            path: path.display().to_string(),
            message,
        });
    }

    let code = Codegen::new().build(&program).code;
    Ok(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_typescript_types() {
        let ts = r#"
            interface User { name: string; count: number; }
            export function greet(u: User): string {
                return `hello ${u.name} (${u.count})`;
            }
        "#;
        let js = transpile_ts(Path::new("demo.ts"), ts).expect("should transpile");
        assert!(!js.contains("interface User"));
        assert!(js.contains("export function greet(u)"));
    }
}
