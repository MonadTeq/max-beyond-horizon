//! JSONC parsing and the minimal in-place settings edits.
//!
//! Split from `settings` under HR-2.2; behaviour-neutral.

use super::*;

/// `text` with `display.gpu_adapter` set to `value` (`None` → `"auto"`).
///
/// The rest of the file — every comment, the key order and the whitespace — is
/// preserved byte for byte: only the value token (or one inserted member line)
/// changes, so the hand-maintained documentation in `settings.jsonc` survives.
/// The value is stored as an adapter name or a class token
/// (`max_render::gpu_adapter`), exactly as the `Setup` dialog reported it.
///
/// * an existing key gets a new value;
/// * a `display` section without the key gets one inserted after its `{`;
/// * a file without a `display` section gets one;
/// * an empty file (or one without a JSON object) becomes a minimal document.
pub fn with_gpu_adapter(text: &str, value: Option<&str>) -> String {
    let value = escape_json_string(value.unwrap_or(GPU_ADAPTER_AUTO));
    let quoted = format!("\"{value}\"");

    let Some((body_start, body_end)) = display_body(text) else {
        return insert_display_section(text, &quoted);
    };

    let body = &text[body_start..body_end];

    match gpu_adapter_value_range(body) {
        Some((value_start, value_end)) => {
            let mut updated = String::with_capacity(text.len() + quoted.len());
            updated.push_str(&text[..body_start + value_start]);
            updated.push_str(&quoted);
            updated.push_str(&text[body_start + value_end..]);

            updated
        }
        None if body.trim().is_empty() => {
            // `"display": {}` — the member is the whole body, no comma.
            let mut updated = String::with_capacity(text.len() + quoted.len() + 24);
            updated.push_str(&text[..body_start]);
            updated.push_str(&format!("\"gpu_adapter\": {quoted}"));
            updated.push_str(&text[body_start..]);

            updated
        }
        None => {
            let mut updated = String::with_capacity(text.len() + quoted.len() + 32);
            updated.push_str(&text[..body_start]);
            updated.push_str(&format!("\n    \"gpu_adapter\": {quoted},"));
            updated.push_str(&text[body_start..]);

            updated
        }
    }
}

/// Writes `display.gpu_adapter` into `path` (the `Setup` dialog's adapter choice).
///
/// A missing file is created with a minimal document; every other I/O or parse
/// problem is returned to the caller (the dialog logs it, the run continues with
/// the in-memory choice).
pub fn save_gpu_adapter(path: impl AsRef<Path>, value: Option<&str>) -> Result<(), SettingsError> {
    let path = path.as_ref();
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(source) if source.kind() == io::ErrorKind::NotFound => String::new(),
        Err(source) => {
            return Err(SettingsError::Io {
                path: path.to_path_buf(),
                source,
            })
        }
    };
    let updated = with_gpu_adapter(&text, value);

    fs::write(path, updated).map_err(|source| SettingsError::Write {
        path: path.to_path_buf(),
        source,
    })
}

/// Minimal document for a file without a JSON object.
pub(crate) fn insert_display_section(text: &str, quoted: &str) -> String {
    let Some(root) = text.as_bytes().iter().position(|byte| *byte == b'{') else {
        return format!(
            "// settings.jsonc - written by the client: the GPU adapter of the anti-aliasing device.\n\
             {{\n  \"display\": {{\n    \"gpu_adapter\": {quoted}\n  }}\n}}\n"
        );
    };

    let mut updated = String::with_capacity(text.len() + quoted.len() + 40);
    updated.push_str(&text[..=root]);
    updated.push_str(&format!(
        "\n  \"display\": {{ \"gpu_adapter\": {quoted} }},"
    ));
    updated.push_str(&text[root + 1..]);

    updated
}

/// Byte range of the **body** of the top-level `display` object.
///
/// Returns `(start, end)` where `start` is just past its `{` and `end` is the
/// index of its matching `}`. Comments and string literals are respected, so a
/// `}` inside a comment or a value cannot end the object early.
pub(crate) fn display_body(text: &str) -> Option<(usize, usize)> {
    let bytes = text.as_bytes();
    let root = skip_trivia(bytes, 0);

    if bytes.get(root) != Some(&b'{') {
        return None;
    }

    let mut index = root + 1;

    loop {
        index = skip_trivia(bytes, index);

        // The comma between two members.
        if bytes.get(index) == Some(&b',') {
            index += 1;

            continue;
        }

        match bytes.get(index)? {
            b'}' => return None,
            b'"' => {}
            _ => return None,
        }

        let key_end = string_end(bytes, index)?;
        let key = &text[index + 1..key_end - 1];
        let colon = skip_trivia(bytes, key_end);

        if bytes.get(colon) != Some(&b':') {
            return None;
        }

        let value = skip_trivia(bytes, colon + 1);

        if key == "display" && bytes.get(value) == Some(&b'{') {
            let end = matching_brace(bytes, value)?;

            return Some((value + 1, end));
        }

        index = skip_value(bytes, value)?;
    }
}

/// Byte range of the value of `gpu_adapter` inside a `display` body.
pub(crate) fn gpu_adapter_value_range(body: &str) -> Option<(usize, usize)> {
    let bytes = body.as_bytes();
    let mut index = 0;

    loop {
        index = skip_trivia(bytes, index);

        // The comma between two members.
        if bytes.get(index) == Some(&b',') {
            index += 1;

            continue;
        }

        match bytes.get(index)? {
            b'}' | b']' => return None,
            b'"' => {}
            _ => return None,
        }

        let key_end = string_end(bytes, index)?;
        let key = &body[index + 1..key_end - 1];
        let colon = skip_trivia(bytes, key_end);

        if bytes.get(colon) != Some(&b':') {
            return None;
        }

        let value = skip_trivia(bytes, colon + 1);
        let end = skip_value(bytes, value)?;

        if key == "gpu_adapter" {
            return Some((value, end));
        }

        index = end;
    }
}

/// Index just past a string literal that starts at `index` (a `"`).
pub(crate) fn string_end(bytes: &[u8], index: usize) -> Option<usize> {
    let mut index = index + 1;

    while index < bytes.len() {
        match bytes[index] {
            b'\\' => index += 2,
            b'"' => return Some(index + 1),
            _ => index += 1,
        }
    }

    None
}

/// Index of the `}` that closes the `{` at `open`.
pub(crate) fn matching_brace(bytes: &[u8], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut index = open;

    while index < bytes.len() {
        match bytes[index] {
            b'"' => {
                index = string_end(bytes, index)?;

                continue;
            }
            b'/' => {
                index = skip_trivia(bytes, index);

                continue;
            }
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;

                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }

        index += 1;
    }

    None
}

/// Index just past a JSON value starting at `index` (object, array or scalar).
pub(crate) fn skip_value(bytes: &[u8], index: usize) -> Option<usize> {
    match *bytes.get(index)? {
        b'"' => string_end(bytes, index),
        b'{' => matching_brace(bytes, index).map(|end| end + 1),
        b'[' => {
            let mut depth = 0usize;
            let mut index = index;

            while index < bytes.len() {
                match bytes[index] {
                    b'"' => {
                        index = string_end(bytes, index)?;

                        continue;
                    }
                    b'/' => {
                        index = skip_trivia(bytes, index);

                        continue;
                    }
                    b'[' => depth += 1,
                    b']' => {
                        depth -= 1;

                        if depth == 0 {
                            return Some(index + 1);
                        }
                    }
                    _ => {}
                }

                index += 1;
            }

            None
        }
        _ => {
            // A scalar (number, `true`, `false`, `null`): up to a delimiter.
            let mut index = index;

            while index < bytes.len() && !matches!(bytes[index], b',' | b'}' | b']') {
                index += 1;
            }

            Some(index)
        }
    }
}

/// Index of the first non-trivia byte from `index` (comments and blanks skipped).
pub(crate) fn skip_trivia(bytes: &[u8], index: usize) -> usize {
    let mut index = index;

    loop {
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }

        match (bytes.get(index), bytes.get(index + 1)) {
            (Some(b'/'), Some(b'/')) => {
                while index < bytes.len() && bytes[index] != b'\n' {
                    index += 1;
                }
            }
            (Some(b'/'), Some(b'*')) => {
                index += 2;

                while index < bytes.len()
                    && !(bytes[index] == b'*' && bytes.get(index + 1) == Some(&b'/'))
                {
                    index += 1;
                }

                index = (index + 2).min(bytes.len());
            }
            _ => return index,
        }
    }
}

/// Escapes a value for a JSON string literal (`"` and `\`).
pub(crate) fn escape_json_string(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());

    for character in value.chars() {
        match character {
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            other => escaped.push(other),
        }
    }

    escaped
}

/// Removes JSONC comments and trailing commas, preserving the byte layout.
///
/// Bytes of a comment (or of a removed trailing comma) are replaced with spaces,
/// and line breaks are kept, so `serde_json` line/column numbers point into the
/// original file. String literals are respected: `//` inside `"http://…"` is
/// part of the value, not a comment.
pub fn strip_jsonc(text: &str) -> String {
    let source = text.strip_prefix('\u{feff}').unwrap_or(text);
    let bytes = source.as_bytes();
    let mut out = bytes.to_vec();
    let mut index = 0;
    let mut in_string = false;
    let mut escaped = false;

    while index < bytes.len() {
        let byte = bytes[index];

        if in_string {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
            }

            index += 1;
            continue;
        }

        match byte {
            b'"' => {
                in_string = true;
                index += 1;
            }
            b'/' if bytes.get(index + 1) == Some(&b'/') => {
                while index < bytes.len() && bytes[index] != b'\n' {
                    out[index] = b' ';
                    index += 1;
                }
            }
            b'/' if bytes.get(index + 1) == Some(&b'*') => {
                out[index] = b' ';
                out[index + 1] = b' ';
                index += 2;

                while index < bytes.len() {
                    if bytes[index] == b'*' && bytes.get(index + 1) == Some(&b'/') {
                        out[index] = b' ';
                        out[index + 1] = b' ';
                        index += 2;
                        break;
                    }

                    if bytes[index] != b'\n' {
                        out[index] = b' ';
                    }

                    index += 1;
                }
            }
            _ => index += 1,
        }
    }

    remove_trailing_commas(&mut out);

    // Replacing whole comment bytes with ASCII spaces keeps the text valid
    // UTF-8: only ASCII bytes inside comments are touched.
    String::from_utf8(out).expect("comment stripping keeps valid UTF-8")
}

/// Replaces a comma that is followed only by whitespace and `}`/`]` with a space.
pub(crate) fn remove_trailing_commas(bytes: &mut [u8]) {
    let mut in_string = false;
    let mut escaped = false;
    let mut index = 0;

    while index < bytes.len() {
        let byte = bytes[index];

        if in_string {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
            }

            index += 1;
            continue;
        }

        match byte {
            b'"' => {
                in_string = true;
                index += 1;
            }
            b',' => {
                let mut lookahead = index + 1;

                while lookahead < bytes.len() && bytes[lookahead].is_ascii_whitespace() {
                    lookahead += 1;
                }

                if matches!(bytes.get(lookahead), Some(b'}') | Some(b']')) {
                    bytes[index] = b' ';
                }

                index += 1;
            }
            _ => index += 1,
        }
    }
}
