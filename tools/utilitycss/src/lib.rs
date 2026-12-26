//! Build-time utility CSS compilation for WebDeck browser surfaces.
//!
//! The compiler stays in Rust and the filesystem is deliberately outside the
//! upstream compiler facade: this crate only discovers deterministic source
//! files, feeds their bytes to `windrust-compiler`, and serializes the result.

#![forbid(unsafe_code)]

use std::{
    collections::HashSet,
    fmt, fs,
    path::{Path, PathBuf},
};

use windrust_compiler::{CandidateInput, Compiler, CompilerConfig, SourceInput};
use windrust_diagnostics::Severity;
use windrust_span::SourceId;
use windrust_stylesheet::{
    extract_build_directives, transform_stylesheet, ReferenceStylesheet, StylesheetInput,
};

const SOURCE_EXTENSIONS: &[&str] = &["html", "htm", "js", "jsx", "ts", "tsx", "vue", "svelte"];
const IGNORED_DIRECTORIES: &[&str] = &[".git", "dist", "node_modules", "target"];
const SEMANTIC_RECIPE_PREFIX: &str = "ui-";

/// One formatted compiler diagnostic, already source-qualified when possible.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UtilityDiagnostic {
    pub severity: Severity,
    pub text: String,
}

/// Compiler output plus formatted non-fatal diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UtilityBuild {
    pub css: String,
    pub diagnostics: Vec<UtilityDiagnostic>,
    pub sources: usize,
    pub candidates: usize,
    pub rules: usize,
}

/// Error returned by source discovery, IO, or compiler input validation.
#[derive(Debug)]
pub struct UtilityCssError(String);

impl fmt::Display for UtilityCssError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for UtilityCssError {}

fn error(message: impl Into<String>) -> UtilityCssError {
    UtilityCssError(message.into())
}

fn severity_name(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Note => "note",
        Severity::Help => "help",
    }
}

fn format_diagnostic(diagnostic: &windrust_diagnostics::Diagnostic) -> String {
    let location = match (diagnostic.source(), diagnostic.span()) {
        (Some(source), Some(span)) => {
            format!("{}:{}-{}", source.as_str(), span.start(), span.end())
        }
        (Some(source), None) => source.as_str().to_owned(),
        (None, Some(span)) => format!("{}-{}", span.start(), span.end()),
        (None, None) => String::new(),
    };
    format!(
        "{}{}: {} [{}]",
        if location.is_empty() {
            String::new()
        } else {
            format!("{location}: ")
        },
        severity_name(diagnostic.severity()),
        diagnostic.message(),
        diagnostic.code().as_str(),
    )
}

fn collect_diagnostics<'a>(
    compiler_diagnostics: impl IntoIterator<Item = &'a windrust_diagnostics::Diagnostic>,
    diagnostics: &mut Vec<UtilityDiagnostic>,
    errors: &mut Vec<String>,
) {
    for diagnostic in compiler_diagnostics {
        let text = format_diagnostic(diagnostic);
        if diagnostic.severity() == Severity::Error {
            errors.push(text.clone());
        }
        diagnostics.push(UtilityDiagnostic {
            severity: diagnostic.severity(),
            text,
        });
    }
}

fn supported_source(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| SOURCE_EXTENSIONS.contains(&extension))
}

fn discover_input(path: &Path, files: &mut Vec<PathBuf>) -> Result<(), UtilityCssError> {
    if path.is_file() {
        if supported_source(path) {
            files.push(path.to_path_buf());
        }
        return Ok(());
    }
    if !path.is_dir() {
        return Err(error(format!(
            "utility CSS input does not exist: {}",
            path.display()
        )));
    }
    let mut entries = fs::read_dir(path)
        .map_err(|io| {
            error(format!(
                "cannot read utility CSS input {}: {io}",
                path.display()
            ))
        })?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|io| {
            error(format!(
                "cannot read utility CSS input {}: {io}",
                path.display()
            ))
        })?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let child = entry.path();
        if child.is_dir()
            && child
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| IGNORED_DIRECTORIES.contains(&name))
        {
            continue;
        }
        discover_input(&child, files)?;
    }
    Ok(())
}

/// Discovers supported source files under every input path in deterministic order.
pub fn discover_sources(inputs: &[PathBuf]) -> Result<Vec<PathBuf>, UtilityCssError> {
    let mut files = Vec::new();
    for input in inputs {
        discover_input(input, &mut files)?;
    }
    files.sort();
    files.dedup();
    Ok(files)
}

fn without_css_comments(content: &str) -> String {
    let bytes = content.as_bytes();
    let mut output = String::with_capacity(content.len());
    let mut cursor = 0;
    let mut copied = 0;
    let mut quote = None;
    while cursor < bytes.len() {
        let byte = bytes[cursor];
        if let Some(active_quote) = quote {
            if byte == b'\\' {
                cursor += 2;
                continue;
            }
            if byte == active_quote {
                quote = None;
            }
            cursor += 1;
            continue;
        }
        if matches!(byte, b'\'' | b'"') {
            quote = Some(byte);
            cursor += 1;
            continue;
        }
        if byte == b'/' && bytes.get(cursor + 1) == Some(&b'*') {
            output.push_str(&content[copied..cursor]);
            cursor += 2;
            while cursor + 1 < bytes.len() && !(bytes[cursor] == b'*' && bytes[cursor + 1] == b'/')
            {
                cursor += 1;
            }
            cursor = (cursor + 2).min(bytes.len());
            copied = cursor;
            continue;
        }
        cursor += 1;
    }
    output.push_str(&content[copied..]);
    output
}

fn contains_import_at_rule(content: &str) -> bool {
    let content = without_css_comments(content);
    let bytes = content.as_bytes();
    let mut cursor = 0;
    let mut quote = None;
    while cursor < bytes.len() {
        let byte = bytes[cursor];
        if let Some(active_quote) = quote {
            if byte == b'\\' {
                cursor += 2;
                continue;
            }
            if byte == active_quote {
                quote = None;
            }
            cursor += 1;
            continue;
        }
        if matches!(byte, b'\'' | b'"') {
            quote = Some(byte);
            cursor += 1;
            continue;
        }
        if byte == b'@' {
            let keyword = b"import";
            let start = cursor + 1;
            let end = start + keyword.len();
            if end <= bytes.len()
                && bytes[start..end]
                    .iter()
                    .zip(keyword)
                    .all(|(actual, expected)| actual.to_ascii_lowercase() == *expected)
            {
                let boundary = bytes.get(end).is_none_or(|next| {
                    !(next.is_ascii_alphanumeric() || matches!(next, b'_' | b'-'))
                });
                if boundary {
                    return true;
                }
            }
        }
        cursor += 1;
    }
    false
}

fn selector_prelude_classes(prelude: &str, classes: &mut HashSet<String>) {
    let bytes = prelude.as_bytes();
    let mut cursor = 0;
    let mut parentheses = 0usize;
    let mut bracket_depth = 0usize;
    let mut quote = None;
    while cursor < bytes.len() {
        let byte = bytes[cursor];
        if let Some(active_quote) = quote {
            if byte == b'\\' {
                cursor += 2;
                continue;
            }
            if byte == active_quote {
                quote = None;
            }
            cursor += 1;
            continue;
        }
        match byte {
            b'\'' | b'"' => quote = Some(byte),
            b'(' => parentheses += 1,
            b')' => parentheses = parentheses.saturating_sub(1),
            b'[' => bracket_depth += 1,
            b']' => bracket_depth = bracket_depth.saturating_sub(1),
            b'.' if parentheses == 0
                && bracket_depth == 0
                && cursor + 1 < bytes.len()
                && (bytes[cursor + 1].is_ascii_alphabetic() || bytes[cursor + 1] == b'_') =>
            {
                let start = cursor + 1;
                let mut end = start;
                while end < bytes.len()
                    && (bytes[end].is_ascii_alphanumeric() || matches!(bytes[end], b'_' | b'-'))
                {
                    end += 1;
                }
                if end > start {
                    classes.insert(prelude[start..end].to_owned());
                }
                cursor = end;
                continue;
            }
            _ => {}
        }
        cursor += 1;
    }
}

fn semantic_recipe_classes(content: &str) -> HashSet<String> {
    let content = without_css_comments(content);
    let bytes = content.as_bytes();
    let mut classes = HashSet::new();
    let mut cursor = 0;
    let mut prelude_start = 0;
    let mut quote = None;
    while cursor < bytes.len() {
        let byte = bytes[cursor];
        if let Some(active_quote) = quote {
            if byte == b'\\' {
                cursor += 2;
                continue;
            }
            if byte == active_quote {
                quote = None;
            }
            cursor += 1;
            continue;
        }
        match byte {
            b'\'' | b'"' => quote = Some(byte),
            b'{' => {
                let prelude = content[prelude_start..cursor].trim();
                if !prelude.starts_with('@') {
                    selector_prelude_classes(prelude, &mut classes);
                }
                cursor += 1;
                prelude_start = cursor;
                continue;
            }
            b'}' | b';' => prelude_start = cursor + 1,
            _ => {}
        }
        cursor += 1;
    }
    classes
}

fn push_token_candidates(
    content: &str,
    start: usize,
    end: usize,
    candidates: &mut Vec<CandidateInput>,
) {
    let mut cursor = start;
    while cursor < end {
        while cursor < end && content.as_bytes()[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        let token_start = cursor;
        while cursor < end && !content.as_bytes()[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if token_start < cursor {
            let raw = &content[token_start..cursor];
            if raw.starts_with(SEMANTIC_RECIPE_PREFIX) {
                continue;
            }
            if let Some(span) = windrust_span::Span::new(token_start as u32, cursor as u32) {
                candidates.push(CandidateInput::new(raw, span));
            }
        }
    }
}

fn attribute_boundary(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b':')
}

fn looks_like_regex_literal_start(bytes: &[u8], cursor: usize) -> bool {
    let mut previous = cursor;
    while previous > 0 && bytes[previous - 1].is_ascii_whitespace() {
        previous -= 1;
    }
    if previous == 0 {
        return true;
    }
    if bytes[previous - 1] == b'!' {
        return previous < 2
            || !(bytes[previous - 2].is_ascii_alphanumeric()
                || matches!(bytes[previous - 2], b'_' | b')' | b']'));
    }
    matches!(
        bytes[previous - 1],
        b'{' | b'['
            | b'('
            | b'='
            | b':'
            | b','
            | b'?'
            | b';'
            | b'&'
            | b'|'
            | b'+'
            | b'-'
            | b'*'
            | b'%'
            | b'^'
            | b'~'
            | b'<'
            | b'>'
    )
}

fn skip_regex_literal(bytes: &[u8], mut cursor: usize, end: usize) -> usize {
    let mut character_class = false;
    cursor += 1;
    while cursor < end {
        let byte = bytes[cursor];
        if byte == b'\\' {
            cursor += 2;
            continue;
        }
        if byte == b'[' {
            character_class = true;
        } else if byte == b']' {
            character_class = false;
        } else if byte == b'/' && !character_class {
            cursor += 1;
            while cursor < end && bytes[cursor].is_ascii_alphabetic() {
                cursor += 1;
            }
            return cursor;
        }
        cursor += 1;
    }
    cursor
}

fn push_static_class_attribute_candidates(
    content: &str,
    start: usize,
    end: usize,
    candidates: &mut Vec<CandidateInput>,
) {
    let bytes = content.as_bytes();
    let mut cursor = start;
    let mut expression_depth = 0usize;
    let mut token_start = None;
    let mut quote = None;
    let mut line_comment = false;
    let mut block_comment = false;
    while cursor < end {
        let byte = bytes[cursor];
        if line_comment {
            if matches!(byte, b'\n' | b'\r') {
                line_comment = false;
            }
            cursor += 1;
            continue;
        }
        if block_comment {
            if byte == b'*' && bytes.get(cursor + 1) == Some(&b'/') {
                block_comment = false;
                cursor += 2;
            } else {
                cursor += 1;
            }
            continue;
        }
        if let Some(active_quote) = quote {
            if byte == b'\\' {
                cursor += 2;
                continue;
            }
            if byte == active_quote {
                quote = None;
            }
            cursor += 1;
            continue;
        }
        if expression_depth > 0 && byte == b'/' {
            if bytes.get(cursor + 1) == Some(&b'/') {
                line_comment = true;
                cursor += 2;
                continue;
            }
            if bytes.get(cursor + 1) == Some(&b'*') {
                block_comment = true;
                cursor += 2;
                continue;
            }
        }
        if expression_depth > 0
            && byte == b'/'
            && !matches!(bytes.get(cursor + 1), Some(b'/') | Some(b'*'))
            && looks_like_regex_literal_start(bytes, cursor)
        {
            cursor = skip_regex_literal(bytes, cursor, end);
            continue;
        }
        if expression_depth > 0 && matches!(byte, b'\'' | b'"' | b'`') {
            quote = Some(byte);
            cursor += 1;
            continue;
        }
        if byte == b'{' {
            if let Some(token) = token_start.take() {
                push_token_candidates(content, token, cursor, candidates);
            }
            expression_depth += 1;
        } else if byte == b'}' && expression_depth > 0 {
            expression_depth -= 1;
        } else if expression_depth == 0 && byte.is_ascii_whitespace() {
            if let Some(token) = token_start.take() {
                push_token_candidates(content, token, cursor, candidates);
            }
        } else if expression_depth == 0 && token_start.is_none() {
            token_start = Some(cursor);
        }
        cursor += 1;
    }
    if let Some(token) = token_start {
        push_token_candidates(content, token, end, candidates);
    }
}

fn extract_class_attributes(content: &str, candidates: &mut Vec<CandidateInput>) {
    for (pattern, quote) in [("class=\"", b'"'), ("class='", b'\'')] {
        let mut cursor = 0;
        while let Some(relative) = content[cursor..].find(pattern) {
            let start = cursor + relative;
            if start > 0 && attribute_boundary(content.as_bytes()[start - 1]) {
                cursor = start + pattern.len();
                continue;
            }
            let value_start = start + pattern.len();
            let Some(value_len) = content[value_start..].find(quote as char) else {
                break;
            };
            let value_end = value_start + value_len;
            push_static_class_attribute_candidates(content, value_start, value_end, candidates);
            cursor = value_end + 1;
        }
    }
}

fn extract_string_literals(
    content: &str,
    start: usize,
    end: usize,
    candidates: &mut Vec<CandidateInput>,
) {
    let mut cursor = start;
    while cursor < end {
        let quote = content.as_bytes()[cursor];
        if !matches!(quote, b'\'' | b'"' | b'`') {
            cursor += 1;
            continue;
        }
        let value_start = cursor + 1;
        let mut value_end = value_start;
        while value_end < end {
            if content.as_bytes()[value_end] == b'\\' {
                value_end += 2;
                continue;
            }
            if content.as_bytes()[value_end] == quote {
                break;
            }
            value_end += 1;
        }
        if value_end >= end {
            break;
        }
        push_token_candidates(content, value_start, value_end, candidates);
        cursor = value_end + 1;
    }
}

fn class_attribute_value(
    content: &str,
    start: usize,
    pattern: &str,
    quote: char,
) -> Option<(usize, usize)> {
    let value_start = start + pattern.len();
    let value_len = content.get(value_start..)?.find(quote)?;
    Some((value_start, value_start + value_len))
}

fn extract_bound_class_attributes(content: &str, candidates: &mut Vec<CandidateInput>) {
    for (pattern, quote, direct) in [
        (":class=\"", '"', true),
        (":class='", '\'', true),
        ("v-bind:class=\"", '"', false),
        ("v-bind:class='", '\'', false),
    ] {
        let mut cursor = 0;
        while let Some(relative) = content[cursor..].find(pattern) {
            let start = cursor + relative;
            if direct && start > 0 && attribute_boundary(content.as_bytes()[start - 1]) {
                cursor = start + pattern.len();
                continue;
            }
            let Some((value_start, value_end)) =
                class_attribute_value(content, start, pattern, quote)
            else {
                break;
            };
            extract_string_literals(content, value_start, value_end, candidates);
            cursor = value_end + 1;
        }
    }
}

fn extract_svelte_class_directives(content: &str, candidates: &mut Vec<CandidateInput>) {
    let mut cursor = 0;
    while let Some(relative) = content[cursor..].find("class:") {
        let start = cursor + relative;
        if start > 0 && attribute_boundary(content.as_bytes()[start - 1]) {
            cursor = start + "class:".len();
            continue;
        }
        let name_start = start + "class:".len();
        let mut name_end = name_start;
        while name_end < content.len()
            && !matches!(content.as_bytes()[name_end], b'=' | b'>' | b'/')
            && !content.as_bytes()[name_end].is_ascii_whitespace()
        {
            name_end += 1;
        }
        if name_end > name_start {
            if let Some(span) = windrust_span::Span::new(name_start as u32, name_end as u32) {
                candidates.push(CandidateInput::new(&content[name_start..name_end], span));
            }
        }
        cursor = name_end.max(name_start);
    }
}

fn extract_class_constants(content: &str, candidates: &mut Vec<CandidateInput>) {
    let mut cursor = 0;
    while let Some(relative) = content[cursor..].find("const ") {
        let const_start = cursor + relative + "const ".len();
        let identifier_end = content[const_start..]
            .find(|character: char| !(character.is_ascii_alphanumeric() || character == '_'))
            .map_or(content.len(), |length| const_start + length);
        let identifier = &content[const_start..identifier_end];
        cursor = identifier_end;
        if !identifier.ends_with("_CLASSES") {
            continue;
        }
        let mut position = identifier_end;
        while position < content.len() && content.as_bytes()[position].is_ascii_whitespace() {
            position += 1;
        }
        if content.as_bytes().get(position) != Some(&b'=') {
            continue;
        }
        position += 1;
        while position < content.len() && content.as_bytes()[position].is_ascii_whitespace() {
            position += 1;
        }
        let Some(&quote) = content.as_bytes().get(position) else {
            continue;
        };
        if !matches!(quote, b'\'' | b'"' | b'`') {
            continue;
        }
        let value_start = position + 1;
        let Some(value_len) = content[value_start..].find(quote as char) else {
            continue;
        };
        let value_end = value_start + value_len;
        push_token_candidates(content, value_start, value_end, candidates);
        cursor = value_end + 1;
    }
}

/// Static extraction surfaces understood by the WebDeck adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaticExtractionMode {
    /// HTML-like templates: class attributes/bindings plus `_CLASSES` constants.
    ClassAttributesAndConstants,
    /// TypeScript/JavaScript modules: `_CLASSES` constants only.
    ConstantsOnly,
}

/// Extracts only statically declared utility candidates supported by WebDeck.
///
/// Generic full-text scanning sees ordinary TypeScript (`foo?.bar`, SVG path
/// data, object keys) as Tailwind-like variant syntax and correctly reports it
/// as invalid input. The host-side extractor therefore narrows scanning to Vue
/// or HTML `class` attributes, static string literals in Vue class bindings,
/// plus `_CLASSES` string constants, the convention used by the sandboxed plugin
/// UI. This keeps the compiler adapter thin instead of teaching Rust compiler
/// semantics to TypeScript.
pub fn extract_static_candidates(content: &str, mode: StaticExtractionMode) -> Vec<CandidateInput> {
    let mut candidates = Vec::new();
    if mode == StaticExtractionMode::ClassAttributesAndConstants {
        extract_class_attributes(content, &mut candidates);
        extract_bound_class_attributes(content, &mut candidates);
        extract_svelte_class_directives(content, &mut candidates);
    }
    extract_class_constants(content, &mut candidates);
    candidates
}

fn normalize_line_endings(content: String) -> String {
    content.replace("\r\n", "\n").replace('\r', "\n")
}

/// Compiles all discovered source files into one deterministic utility stylesheet.
///
/// Diagnostics at `error` severity make the build fail because they mean an
/// explicit candidate could not be lowered safely. Warnings remain available
/// to the caller for reporting.
pub fn compile_inputs(inputs: &[PathBuf]) -> Result<UtilityBuild, UtilityCssError> {
    compile_inputs_with_stylesheet(inputs, None)
}

/// Compiles source utilities and prepends one authored stylesheet transformed by `@apply`.
///
/// The authored stylesheet is the semantic-recipe layer: its selectors are preserved, while each
/// `@apply` directive is expanded through the same Rust utility and variant registry used by
/// direct class candidates. Generated utility rules are appended after the authored recipes.
pub fn compile_inputs_with_stylesheet(
    inputs: &[PathBuf],
    stylesheet: Option<&Path>,
) -> Result<UtilityBuild, UtilityCssError> {
    compile_inputs_with_stylesheets(inputs, stylesheet, &[])
}

/// Concatenated stylesheets share one byte stream, so a byte order mark is only valid at
/// the very start of the output. Upstream re-emits the mark for single-file round trips;
/// every stylesheet after the first must drop it or it becomes part of a selector.
fn strip_leading_bom(css: &str) -> &str {
    css.strip_prefix('\u{feff}').unwrap_or(css)
}

/// Resolves `@reference` directives of one stylesheet into compile-time inputs, recursively.
///
/// Paths resolve relative to the referring file. Cycles, chains deeper than 32, and missing
/// files are hard errors: silently ignoring any of them would compile a stylesheet missing
/// the composition inputs its author declared.
fn resolve_references(
    path: &std::path::Path,
    content: &str,
    visiting: &mut Vec<std::path::PathBuf>,
    resolved: &mut std::collections::BTreeSet<std::path::PathBuf>,
) -> Result<Vec<ReferenceStylesheet>, UtilityCssError> {
    const MAX_REFERENCE_DEPTH: usize = 32;
    if visiting.len() >= MAX_REFERENCE_DEPTH {
        return Err(error(format!(
            "{}: @reference chain exceeds the maximum depth of {MAX_REFERENCE_DEPTH}",
            path.display()
        )));
    }
    let mut references = Vec::new();
    // An invalid directive must not silently drop the valid ones: surface the error.
    let directives = extract_build_directives(content).map_err(|cause| {
        error(format!(
            "{}: invalid build directive: {cause}",
            path.display()
        ))
    })?;
    let base = path
        .parent()
        .map_or_else(|| std::path::Path::new("."), |parent| parent);
    for reference in directives.references {
        let candidate = base.join(&reference);
        let resolved_path = std::fs::canonicalize(&candidate).map_err(|cause| {
            error(format!(
                "{}: cannot resolve @reference {reference}: {cause}",
                path.display()
            ))
        })?;
        if visiting.contains(&resolved_path) {
            return Err(error(format!(
                "{}: circular @reference chain through {reference}",
                path.display()
            )));
        }
        if !resolved.insert(resolved_path.clone()) {
            continue;
        }
        let reference_content = std::fs::read_to_string(&resolved_path).map_err(|cause| {
            error(format!(
                "{}: cannot read @reference {reference}: {cause}",
                path.display()
            ))
        })?;
        visiting.push(resolved_path.clone());
        let nested = resolve_references(&resolved_path, &reference_content, visiting, resolved)?;
        visiting.pop();
        references.extend(nested);
        references.push(ReferenceStylesheet {
            source: SourceId::new(resolved_path.to_string_lossy().into_owned()),
            content: reference_content,
        });
    }
    Ok(references)
}

/// Builds stylesheet input with its `@reference` composition inputs resolved.
fn stylesheet_input_with_references(
    path: &std::path::Path,
    content: String,
) -> Result<StylesheetInput, UtilityCssError> {
    let id = path.to_string_lossy().into_owned();
    let mut visiting = vec![std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())];
    let mut resolved = std::collections::BTreeSet::new();
    let references = resolve_references(path, &content, &mut visiting, &mut resolved)?;
    Ok(StylesheetInput::new(SourceId::new(id.clone()), content)
        .with_path(id)
        .with_references(references))
}

/// Compiles source utilities with authored stylesheets in explicit cascade positions.
///
/// The pre-stylesheet is the semantic-recipe layer and is emitted before generated utility
/// rules. Post-stylesheets are emitted after generated utility rules in argument order, which
/// preserves native normalization and integration overrides without bypassing the Rust
/// stylesheet transformer.
pub fn compile_inputs_with_stylesheets(
    inputs: &[PathBuf],
    stylesheet: Option<&Path>,
    post_stylesheets: &[PathBuf],
) -> Result<UtilityBuild, UtilityCssError> {
    let files = discover_sources(inputs)?;
    let stylesheet_content = stylesheet
        .map(|path| {
            fs::read_to_string(path)
                .map_err(|io| error(format!("cannot read {}: {io}", path.display())))
                .map(normalize_line_endings)
        })
        .transpose()?;
    let mut post_contents = Vec::new();
    for path in post_stylesheets {
        let content = fs::read_to_string(path)
            .map_err(|io| error(format!("cannot read {}: {io}", path.display())))
            .map(normalize_line_endings)?;
        if contains_import_at_rule(&content) {
            return Err(error(format!(
                "cannot use @import in post-stylesheet {}: imports are only valid before generated rules",
                path.display()
            )));
        }
        post_contents.push((path, content));
    }
    let recipe_classes = stylesheet_content
        .as_deref()
        .map(semantic_recipe_classes)
        .unwrap_or_default();
    let mut compiler = Compiler::new(CompilerConfig::new());
    for file in &files {
        let content = fs::read_to_string(file)
            .map_err(|io| error(format!("cannot read {}: {io}", file.display())))?;
        let id = file.to_string_lossy().into_owned();
        let input = SourceInput::new(SourceId::new(id.clone()), content).with_path(id);
        let extraction_mode = match file.extension().and_then(|extension| extension.to_str()) {
            Some("html" | "htm" | "vue" | "svelte") => {
                StaticExtractionMode::ClassAttributesAndConstants
            }
            _ => StaticExtractionMode::ConstantsOnly,
        };
        let mut candidates = extract_static_candidates(input.content(), extraction_mode);
        candidates.retain(|candidate| !recipe_classes.contains(candidate.raw()));
        compiler
            .update_source_with_candidates(input, candidates)
            .map_err(|compile| error(format!("{}: {compile}", file.display())))?;
    }
    let output = compiler.build();
    let mut errors = Vec::new();
    let mut diagnostics = Vec::new();
    collect_diagnostics(output.diagnostics().iter(), &mut diagnostics, &mut errors);

    let mut css = output.css().to_owned();
    if let Some((path, content)) = stylesheet.zip(stylesheet_content) {
        let input = stylesheet_input_with_references(path, content)?;
        let transformed = transform_stylesheet(&mut compiler, input);
        collect_diagnostics(transformed.diagnostics(), &mut diagnostics, &mut errors);
        if errors.is_empty() {
            css = format!("{}\n{css}", strip_leading_bom(transformed.css().trim_end()));
        }
    }
    for (path, content) in post_contents {
        let input = stylesheet_input_with_references(path, content)?;
        let transformed = transform_stylesheet(&mut compiler, input);
        collect_diagnostics(transformed.diagnostics(), &mut diagnostics, &mut errors);
        if errors.is_empty() {
            css = format!("{css}\n{}", strip_leading_bom(transformed.css().trim_end()));
        }
    }
    if !errors.is_empty() {
        return Err(error(errors.join("\n")));
    }
    let stats = output.stats();
    Ok(UtilityBuild {
        css,
        diagnostics,
        sources: stats.sources_scanned(),
        candidates: stats.unique_candidates(),
        rules: stats.rules_generated(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiles_utility_candidates_from_vue_and_typescript_sources() {
        let root =
            std::env::temp_dir().join(format!("webdeck-utilitycss-test-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        fs::write(
            root.join("Widget.vue"),
            r#"<div class="flex items-center gap-2 p-4"></div>"#,
        )
        .unwrap();
        fs::write(
            root.join("tour.ts"),
            r#"const TOUR_CLASSES = 'absolute rounded-lg shadow-lg'; const value = data?.items[0];"#,
        )
        .unwrap();

        let build = compile_inputs(std::slice::from_ref(&root)).unwrap();

        assert!(build.css.contains(".flex{display:flex;}"));
        assert!(build.css.contains(".p-4{padding:1rem;}"));
        assert!(build.css.contains(".rounded-lg{border-radius:0.5rem;}"));
        assert_eq!(build.sources, 2);
        assert!(build.diagnostics.is_empty());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn post_stylesheets_are_emitted_after_generated_utilities_in_order() {
        let root =
            std::env::temp_dir().join(format!("webdeck-utilitycss-order-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let source = root.join("View.svelte");
        fs::write(&source, r#"<div class="flex"></div>"#).unwrap();
        let pre = root.join("pre.css");
        let first = root.join("first.css");
        let second = root.join("second.css");
        fs::write(&pre, ".recipe { display: grid; }").unwrap();
        fs::write(&first, "button { cursor: pointer; }").unwrap();
        fs::write(&second, ".settings-shell { color: red; }").unwrap();

        let build = compile_inputs_with_stylesheets(
            std::slice::from_ref(&source),
            Some(&pre),
            &[first, second],
        )
        .unwrap();

        let recipe = build.css.find(".recipe").unwrap();
        let utility = build.css.find(".flex{display:flex;}").unwrap();
        let base = build.css.find("button").unwrap();
        let settings = build.css.find(".settings-shell").unwrap();
        assert!(recipe < utility);
        assert!(utility < base);
        assert!(base < settings);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn authored_stylesheet_line_endings_are_deterministic() {
        let root =
            std::env::temp_dir().join(format!("webdeck-utilitycss-crlf-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let source = root.join("View.svelte");
        let pre = root.join("pre.css");
        let post = root.join("post.css");
        fs::write(&source, r#"<div class="flex"></div>"#).unwrap();
        fs::write(&pre, ".recipe {\r\n  display: grid;\r\n}\r\n").unwrap();
        fs::write(&post, "button {\r\n  cursor: pointer;\r\n}\r\n").unwrap();

        let build =
            compile_inputs_with_stylesheets(std::slice::from_ref(&source), Some(&pre), &[post])
                .unwrap();

        assert!(!build.css.contains('\r'));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn recipe_detection_ignores_comments_and_functional_pseudos() {
        let classes = semantic_recipe_classes(
            "/* .flex */ .ui-real { display: grid; } .box:not(.flex) { color: red; }",
        );

        assert!(classes.contains("ui-real"));
        assert!(classes.contains("box"));
        assert!(!classes.contains("flex"));
        assert!(semantic_recipe_classes(".parent .flex { color: red; }").contains("flex"));
        assert!(!semantic_recipe_classes(".parent { content: '/* .flex */'; }").contains("flex"));
    }

    #[test]
    fn mixed_svelte_class_attributes_keep_static_tokens() {
        let candidates = extract_static_candidates(
            r#"<div class="flex {extra} p-2"></div>"#,
            StaticExtractionMode::ClassAttributesAndConstants,
        );

        let raws = candidates
            .iter()
            .map(CandidateInput::raw)
            .collect::<Vec<_>>();
        assert_eq!(raws, ["flex", "p-2"]);
    }

    #[test]
    fn import_detection_ignores_strings_and_is_case_insensitive() {
        assert!(!contains_import_at_rule(r#"x { content: '@import'; }"#));
        assert!(contains_import_at_rule("@IMPORT 'theme.css';"));
    }

    #[test]
    fn recipe_detection_handles_escaped_backslashes_in_strings() {
        let classes =
            semantic_recipe_classes(".a { content: '\\\\'; } .ui-real { display: grid; }");

        assert!(classes.contains("ui-real"));
    }

    #[test]
    fn mixed_svelte_expressions_ignore_braces_inside_strings() {
        let candidates = extract_static_candidates(
            r#"<div class="{label('{')} flex"></div>"#,
            StaticExtractionMode::ClassAttributesAndConstants,
        );

        let raws = candidates
            .iter()
            .map(CandidateInput::raw)
            .collect::<Vec<_>>();
        assert_eq!(raws, ["flex"]);
    }

    #[test]
    fn mixed_svelte_expressions_ignore_regex_literals() {
        let candidates = extract_static_candidates(
            r#"<div class="{/'/ .test(value)} flex"></div>"#,
            StaticExtractionMode::ClassAttributesAndConstants,
        );

        let raws = candidates
            .iter()
            .map(CandidateInput::raw)
            .collect::<Vec<_>>();
        assert_eq!(raws, ["flex"]);
    }

    #[test]
    fn mixed_svelte_expressions_handle_regex_starting_with_equals() {
        let candidates = extract_static_candidates(
            r#"<div class="{/=/ .test(value)} flex"></div>"#,
            StaticExtractionMode::ClassAttributesAndConstants,
        );

        let raws = candidates
            .iter()
            .map(CandidateInput::raw)
            .collect::<Vec<_>>();
        assert_eq!(raws, ["flex"]);
    }

    #[test]
    fn mixed_svelte_expressions_do_not_confuse_non_null_division_with_regex() {
        let candidates = extract_static_candidates(
            r#"<div class="{rowCount! / 2 > 1 ? wide : narrow} flex"></div>"#,
            StaticExtractionMode::ClassAttributesAndConstants,
        );

        let raws = candidates
            .iter()
            .map(CandidateInput::raw)
            .collect::<Vec<_>>();
        assert_eq!(raws, ["flex"]);
    }

    #[test]
    fn post_stylesheet_imports_are_rejected() {
        let root =
            std::env::temp_dir().join(format!("webdeck-utilitycss-import-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let source = root.join("View.svelte");
        let post = root.join("post.css");
        fs::write(&source, r#"<div class="flex"></div>"#).unwrap();
        fs::write(
            &post,
            "@import url('theme.css');
button { cursor: pointer; }",
        )
        .unwrap();

        let error = compile_inputs_with_stylesheets(std::slice::from_ref(&source), None, &[post])
            .unwrap_err();

        assert!(error.to_string().contains("cannot use @import"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn static_extraction_ignores_typescript_control_flow() {
        let candidates = extract_static_candidates(
            "const value = data?.items[0]; const LABEL_CLASSES = 'flex p-2';",
            StaticExtractionMode::ConstantsOnly,
        );

        let raws = candidates
            .iter()
            .map(CandidateInput::raw)
            .collect::<Vec<_>>();
        assert_eq!(raws, ["flex", "p-2"]);
    }

    #[test]
    fn vue_binding_object_keys_are_static_candidates() {
        let candidates = extract_static_candidates(
            r#"<div :class="{ 'text-red-500 flex': active, 'p-2': selected }"></div>"#,
            StaticExtractionMode::ClassAttributesAndConstants,
        );

        let raws = candidates
            .iter()
            .map(CandidateInput::raw)
            .collect::<Vec<_>>();
        assert_eq!(raws, ["text-red-500", "flex", "p-2"]);
    }

    #[test]
    fn svelte_class_directives_are_static_candidates() {
        let candidates = extract_static_candidates(
            r#"<dialog class="flex" class:z-24={nonModal}></dialog>"#,
            StaticExtractionMode::ClassAttributesAndConstants,
        );

        let raws = candidates
            .iter()
            .map(CandidateInput::raw)
            .collect::<Vec<_>>();
        assert_eq!(raws, ["flex", "z-24"]);
    }

    #[test]
    fn dynamic_svelte_class_attributes_are_left_to_constants() {
        let candidates = extract_static_candidates(
            r#"<script>const MODAL_CLASSES = 'flex p-2';</script><dialog class={`${MODAL_CLASSES}`} class:z-24={nonModal}></dialog>"#,
            StaticExtractionMode::ClassAttributesAndConstants,
        );

        let raws = candidates
            .iter()
            .map(CandidateInput::raw)
            .collect::<Vec<_>>();
        assert_eq!(raws, ["z-24", "flex", "p-2"]);
    }

    #[test]
    fn semantic_recipe_classes_are_not_utility_candidates() {
        let candidates = extract_static_candidates(
            r#"<button class="ui-action-row flex"></button>"#,
            StaticExtractionMode::ClassAttributesAndConstants,
        );

        let raws = candidates
            .iter()
            .map(CandidateInput::raw)
            .collect::<Vec<_>>();
        assert_eq!(raws, ["flex"]);
    }

    #[test]
    fn authored_apply_recipes_are_prepended_to_generated_utilities() {
        let root =
            std::env::temp_dir().join(format!("webdeck-utilitycss-apply-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let source = root.join("Component.svelte");
        let recipes = root.join("recipes.css");
        fs::write(&source, r#"<button class="ui-action-row flex"></button>"#).unwrap();
        fs::write(
            &recipes,
            ".ui-action-row { @apply flex justify-end gap-2; }",
        )
        .unwrap();

        let build =
            compile_inputs_with_stylesheet(std::slice::from_ref(&source), Some(recipes.as_path()))
                .unwrap();

        assert!(build.css.starts_with(".ui-action-row{display:flex;"));
        assert!(build.css.contains("justify-content:flex-end"));
        assert!(build.css.contains(".flex{display:flex;}"));
        assert!(build.diagnostics.is_empty());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn authored_recipe_names_are_not_scanned_as_utilities() {
        let root =
            std::env::temp_dir().join(format!("webdeck-utilitycss-names-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let source = root.join("Component.svelte");
        let recipes = root.join("recipes.css");
        fs::write(&source, r#"<span class="hidden-label flex"></span>"#).unwrap();
        fs::write(&recipes, ".hidden-label { @apply hidden; }").unwrap();

        let build =
            compile_inputs_with_stylesheet(std::slice::from_ref(&source), Some(recipes.as_path()))
                .unwrap();

        assert!(build.css.contains(".hidden-label{display:none;}"));
        assert!(build.diagnostics.is_empty());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn unknown_apply_utilities_are_fatal_diagnostics() {
        let root =
            std::env::temp_dir().join(format!("webdeck-utilitycss-error-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let source = root.join("Component.svelte");
        let recipes = root.join("recipes.css");
        fs::write(&source, r#"<button class="flex"></button>"#).unwrap();
        fs::write(&recipes, ".broken { @apply definitely-not-a-utility; }").unwrap();

        let error =
            compile_inputs_with_stylesheet(std::slice::from_ref(&source), Some(recipes.as_path()))
                .unwrap_err();

        assert!(error.to_string().contains("apply.unknown-utility"));
        fs::remove_dir_all(root).unwrap();
    }
}
