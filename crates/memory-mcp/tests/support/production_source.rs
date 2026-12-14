//! Production source inventory for architecture lints. A test-only parent
//! excludes its external children even if they have no cfg attributes.
use super::rust_source::{self, is_identifier};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub(super) fn production_files(root: &Path) -> Vec<PathBuf> {
    let mut files = rust_files(root);
    let mut excluded = BTreeSet::new();
    for file in &files {
        let source =
            std::fs::read_to_string(file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        if !source.contains("cfg") || !source.contains("mod") {
            continue;
        }
        let tokens =
            rust_source::tokenize(&source).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        let dir = match file.file_name().and_then(|n| n.to_str()) {
            Some("lib.rs" | "main.rs" | "mod.rs") => {
                file.parent().expect("module directory").to_owned()
            }
            _ => file.with_extension(""),
        };
        let mut i = 0;
        while i < tokens.len() {
            if let Some(end) =
                test_cfg_item_end(&tokens, i).unwrap_or_else(|e| panic!("{}: {e}", file.display()))
            {
                if tokens[end].text == ";" && tokens[end - 2].text == "mod" {
                    excluded.insert(dir.join(&tokens[end - 1].text));
                }
                i = end + 1;
            } else if rust_source::is_open_group(&tokens[i].text) {
                i = rust_source::matching_group(&tokens, i)
                    .unwrap_or_else(|| panic!("unclosed group in {}", file.display()))
                    + 1;
            } else {
                i += 1;
            }
        }
    }
    files.retain(|file| {
        !file
            .with_extension("")
            .ancestors()
            .any(|dir| excluded.contains(dir))
    });
    files
}

pub(super) fn rust_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(directory) = stack.pop() {
        let entries = std::fs::read_dir(&directory)
            .unwrap_or_else(|error| panic!("{} is not readable: {error}", directory.display()));
        for entry in entries {
            let entry = entry.unwrap_or_else(|error| {
                panic!("unreadable entry in {}: {error}", directory.display())
            });
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CfgValue {
    True,
    False,
    Unknown,
}

pub(super) fn test_cfg_item_end(
    tokens: &[rust_source::Token],
    attribute: usize,
) -> Result<Option<usize>, String> {
    if tokens.get(attribute).is_none_or(|token| token.text != "#")
        || tokens
            .get(attribute + 1)
            .is_none_or(|token| token.text != "[")
        || tokens
            .get(attribute + 2)
            .is_none_or(|token| token.text != "cfg")
    {
        return Ok(None);
    }
    let attribute_end = rust_source::matching_group(tokens, attribute + 1)
        .ok_or_else(|| "unterminated cfg attribute".to_string())?;
    let expression_open = attribute + 3;
    if tokens
        .get(expression_open)
        .is_none_or(|token| token.text != "(")
    {
        return Err("expected a parenthesized cfg expression".into());
    }
    let expression_end = rust_source::matching_group(tokens, expression_open)
        .ok_or_else(|| "unterminated cfg expression".to_string())?;
    if expression_end + 1 != attribute_end {
        return Err("unexpected tokens after cfg expression".into());
    }
    if cfg_value_when_test_is_false(&tokens[expression_open + 1..expression_end])?
        != CfgValue::False
    {
        return Ok(None);
    }

    let mut cursor = attribute_end + 1;
    let mut angles = 0usize;
    let mut semicolon_item = false;
    let mut kind_found = false;
    while cursor < tokens.len() {
        let text = tokens[cursor].text.as_str();
        if angles == 0 {
            if !kind_found {
                match text {
                    "const" => {
                        semicolon_item = tokens
                            .get(cursor + 1)
                            .is_none_or(|token| token.text != "fn");
                        kind_found = true;
                    }
                    "static" | "type" | "use" => {
                        semicolon_item = true;
                        kind_found = true;
                    }
                    "fn" | "mod" | "impl" | "struct" | "enum" | "trait" => kind_found = true,
                    _ => {}
                }
            }
            match text {
                ";" => return Ok(Some(cursor)),
                "{" if !semicolon_item => {
                    return rust_source::matching_group(tokens, cursor)
                        .map(Some)
                        .ok_or_else(|| "unterminated cfg-gated item".to_string());
                }
                _ => {}
            }
        }
        if rust_source::is_open_group(text) {
            cursor = rust_source::matching_group(tokens, cursor)
                .ok_or_else(|| "unterminated cfg-gated signature group".to_string())?
                + 1;
            continue;
        }
        match text {
            "<" => angles += 1,
            ">" if angles > 0 => angles -= 1,
            _ => {}
        }
        cursor += 1;
    }
    Err("cfg-gated item has no body or semicolon".to_string())
}

fn cfg_value_when_test_is_false(expression: &[rust_source::Token]) -> Result<CfgValue, String> {
    let Some(first) = expression.first() else {
        return Err("empty cfg expression".into());
    };
    if matches!(first.text.as_str(), "all" | "any" | "not") {
        if !expression.get(1).is_some_and(|token| token.text == "(") {
            return Err(format!("unsupported cfg predicate `{}`", first.text));
        }
        let close = rust_source::matching_group(expression, 1)
            .ok_or_else(|| format!("unterminated `{}` predicate", first.text))?;
        if close + 1 != expression.len() {
            return Err(format!("unexpected tokens in `{}` predicate", first.text));
        }
        let arguments = split_cfg_arguments(&expression[2..close])?;
        if first.text == "not" {
            if arguments.len() != 1 {
                return Err("`not` cfg predicate requires exactly one argument".into());
            }
            return Ok(match cfg_value_when_test_is_false(arguments[0])? {
                CfgValue::True => CfgValue::False,
                CfgValue::False => CfgValue::True,
                CfgValue::Unknown => CfgValue::Unknown,
            });
        }

        let values = arguments
            .iter()
            .map(|argument| cfg_value_when_test_is_false(argument))
            .collect::<Result<Vec<_>, _>>()?;
        return if first.text == "all" {
            if values.contains(&CfgValue::False) {
                Ok(CfgValue::False)
            } else if values.contains(&CfgValue::Unknown) {
                Ok(CfgValue::Unknown)
            } else {
                Ok(CfgValue::True)
            }
        } else if values.contains(&CfgValue::True) {
            Ok(CfgValue::True)
        } else if values.contains(&CfgValue::Unknown) {
            Ok(CfgValue::Unknown)
        } else {
            Ok(CfgValue::False)
        };
    }

    if expression.len() == 1 && is_identifier(&first.text) {
        return Ok(if first.text == "test" {
            CfgValue::False
        } else {
            CfgValue::Unknown
        });
    }
    if expression.len() == 3
        && is_identifier(&expression[0].text)
        && expression[1].text == "="
        && expression[2].text == "<literal>"
    {
        return Ok(CfgValue::Unknown);
    }
    Err(format!(
        "unsupported cfg expression `{}`",
        expression
            .iter()
            .map(|t| t.text.as_str())
            .collect::<String>()
    ))
}

fn split_cfg_arguments(
    expression: &[rust_source::Token],
) -> Result<Vec<&[rust_source::Token]>, String> {
    if expression.is_empty() {
        return Ok(Vec::new());
    }
    let mut arguments = Vec::new();
    let mut start = 0;
    let mut index = 0;
    while index < expression.len() {
        if rust_source::is_open_group(&expression[index].text) {
            index = rust_source::matching_group(expression, index)
                .ok_or_else(|| "unterminated group in cfg expression".to_string())?
                + 1;
        } else if expression[index].text == "," {
            if start == index {
                return Err("empty argument in cfg expression".into());
            }
            arguments.push(&expression[start..index]);
            start = index + 1;
            index += 1;
        } else {
            index += 1;
        }
    }
    if start < expression.len() {
        arguments.push(&expression[start..]);
    }
    Ok(arguments)
}
