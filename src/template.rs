//! Custom commands with placeholders, such as `notify-send {title}`.

use anyhow::{Context, Result, bail};

/// Splits a command line into arguments like a shell would, without running one.
pub fn split(command: &str) -> Result<Vec<String>> {
    let arguments =
        shlex::split(command).with_context(|| format!("{command:?}: unclosed quote"))?;
    if arguments.is_empty() {
        bail!("the command is empty");
    }
    Ok(arguments)
}

/// Replaces each `{name}` by its value. `{{name}}` stays as a literal `{name}`,
/// and braces around anything but a lowercase word are left alone.
///
/// Values come from outside, such as window titles set by web pages. They are
/// never split or scanned again, so they cannot add arguments or placeholders.
pub fn fill(argument: &str, value: impl Fn(&str) -> Option<String>) -> Result<String> {
    let mut result = String::new();
    let mut rest = argument;
    while let Some(start) = rest.find('{') {
        result.push_str(&rest[..start]);
        rest = &rest[start..];
        let literal = rest.starts_with("{{");
        let (open, close) = if literal { ("{{", "}}") } else { ("{", "}") };
        let name = rest[open.len()..].split(|c: char| !c.is_ascii_lowercase() && c != '_').next();
        let name = name.unwrap_or_default();
        let is_placeholder = !name.is_empty() && rest[open.len() + name.len()..].starts_with(close);
        if !is_placeholder {
            result.push_str(open);
            rest = &rest[open.len()..];
            continue;
        }
        if literal {
            result.push_str(&format!("{{{name}}}"));
        } else {
            result
                .push_str(&value(name).with_context(|| format!("unknown placeholder {{{name}}}"))?);
        }
        rest = &rest[open.len() + name.len() + close.len()..];
    }
    Ok(result + rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_placeholders() {
        let fill = |s| fill(s, |name| (name == "title").then(|| "{id} $(x) ü".to_owned()));
        assert_eq!(fill("a {title}!").unwrap(), "a {id} $(x) ü!");
        assert_eq!(fill("{{title}}").unwrap(), "{title}");
        assert_eq!(fill(r#"{"a":{"b":1}} { {}"#).unwrap(), r#"{"a":{"b":1}} { {}"#);
        assert!(fill("{titel}").is_err());
    }
}
