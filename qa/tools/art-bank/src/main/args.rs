//! Command-line option parsing: single values, repeated patterns and the scale
//! list.
//!
//! Split from `main` under HR-2.2; behaviour-neutral.

use super::*;

pub(super) fn option(arguments: &[String], name: &str) -> Option<String> {
    arguments
        .iter()
        .position(|argument| argument == name)
        .and_then(|index| arguments.get(index + 1))
        .cloned()
}

/// Every value of a repeatable option (`--only A --only B`).
pub(super) fn patterns(arguments: &[String], name: &str) -> Result<Vec<String>> {
    let mut values = Vec::new();
    let mut index = 0;

    while index < arguments.len() {
        if arguments[index] == name {
            let value = arguments
                .get(index + 1)
                .with_context(|| format!("`{name}` needs a pattern"))?;

            values.push(value.clone());
            index += 2;
        } else {
            index += 1;
        }
    }

    Ok(values)
}

/// `--scales 2,4` (the default is every banked scale).
pub(super) fn scales(arguments: &[String]) -> Result<Vec<u32>> {
    let Some(value) = option(arguments, "--scales") else {
        return Ok(SCALES.to_vec());
    };

    let mut scales = Vec::new();

    for part in value.split(',') {
        let scale: u32 = part
            .trim()
            .parse()
            .with_context(|| format!("`--scales`: `{part}` is not a scale"))?;

        anyhow::ensure!(
            SCALES.contains(&scale),
            "`--scales`: x{scale} is not banked (expected 2 or 4)"
        );

        if !scales.contains(&scale) {
            scales.push(scale);
        }
    }

    anyhow::ensure!(!scales.is_empty(), "`--scales` is empty");

    Ok(scales)
}
