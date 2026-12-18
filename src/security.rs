//! Path boundary validation, HTML sanitization, and external link validation.

use crate::models::{AppError, AppResult};
use std::path::{Path, PathBuf};

/// Canonicalize `root` and `candidate` and require the candidate to resolve inside the root.
pub fn resolve_within(root: &Path, candidate: &Path) -> AppResult<PathBuf> {
    let root_real = std::fs::canonicalize(root)
        .map_err(|_| AppError::new("root_missing", "The course folder could not be found."))?;
    let candidate_real = std::fs::canonicalize(candidate)
        .map_err(|_| AppError::new("file_missing", "The file could not be found."))?;
    if !candidate_real.starts_with(&root_real) {
        return Err(AppError::new(
            "outside_root",
            "The file is outside the course folder.",
        ));
    }
    Ok(candidate_real)
}

/// Like [`resolve_within`] but does not require the candidate to exist yet; canonicalizes the
/// nearest existing ancestor and verifies the final path stays inside `root`.
pub fn resolve_destination_outside_roots(
    roots: &[PathBuf],
    destination: &Path,
) -> AppResult<PathBuf> {
    if !destination.is_absolute() {
        return Err(AppError::new(
            "invalid_destination",
            "Choose an absolute destination path.",
        ));
    }
    let normalized = normalize_absolute(destination)?;
    let resolved = canonicalize_with_missing_tail(&normalized);
    for root in roots {
        if let Ok(root_real) = std::fs::canonicalize(root)
            && resolved.starts_with(&root_real)
        {
            return Err(AppError::new(
                "inside_course",
                "The destination cannot be inside a course folder.",
            ));
        }
    }
    Ok(normalized)
}

fn normalize_absolute(path: &Path) -> AppResult<PathBuf> {
    use std::path::Component;
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(_) | Component::RootDir => out.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    return Err(AppError::new(
                        "invalid_destination",
                        "The destination path is invalid.",
                    ));
                }
            }
            Component::Normal(part) => out.push(part),
        }
    }
    Ok(out)
}

/// Canonicalizes the nearest existing ancestor and reattaches the remaining components.
/// This gives the same representation as `canonicalize(root)` even for a file that does not
/// exist yet, including Windows verbatim path prefixes and symlinked parents.
fn canonicalize_with_missing_tail(path: &Path) -> PathBuf {
    let mut existing = path.to_path_buf();
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    while !existing.exists() {
        if let Some(name) = existing.file_name() {
            tail.push(name.to_os_string());
        }
        if !existing.pop() {
            break;
        }
    }
    let mut resolved = std::fs::canonicalize(&existing).unwrap_or(existing);
    for part in tail.into_iter().rev() {
        resolved.push(part);
    }
    resolved
}

/// Validate a URL that is about to be opened in the system browser.
pub fn validate_external_url(url: &str) -> AppResult<()> {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control()) {
        return Err(AppError::new("invalid_url", "That link is not valid."));
    }
    let lower = trimmed.to_ascii_lowercase();
    for scheme in ["http://", "https://", "mailto:"] {
        if lower.starts_with(scheme) && trimmed.len() > scheme.len() {
            if scheme != "mailto:"
                && trimmed[scheme.len()..]
                    .chars()
                    .all(|c| c == '/' || c == '\\')
            {
                return Err(AppError::new("invalid_url", "That link is not valid."));
            }
            return Ok(());
        }
    }
    Err(AppError::new(
        "invalid_url",
        "Only web and email links can be opened.",
    ))
}

/// Sanitize note HTML with the allowlist from the spec (§8.3).
pub fn sanitize_note_html(html: &str) -> String {
    use std::collections::HashSet;

    let tags: HashSet<&str> = [
        "p",
        "br",
        "strong",
        "em",
        "u",
        "s",
        "h1",
        "h2",
        "h3",
        "ul",
        "ol",
        "li",
        "a",
        "code",
        "pre",
        "blockquote",
        "hr",
    ]
    .into_iter()
    .collect();
    let mut builder = ammonia::Builder::default();
    builder
        .tags(tags)
        .tag_attributes(
            [("a", {
                let mut attributes = HashSet::new();
                attributes.insert("href");
                attributes
            })]
            .into_iter()
            .collect(),
        )
        .url_schemes(["http", "https", "mailto"].into_iter().collect())
        .link_rel(Some("noopener noreferrer"))
        .strip_comments(true);
    builder.clean(html).to_string()
}

/// Very small plain-text extraction used for validation and search indexes when the editor
/// supplies text separately.
pub fn strip_html(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    let cleaned = ammonia::clean(&out.replace("<", "&lt;").replace(">", "&gt;"));
    cleaned
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#x27;", "'")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn resolve_within_accepts_inside_and_rejects_outside_and_symlink_escape() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("course");
        let inside = root.join("ch").join("v.mp4");
        let outside = dir.path().join("outside.txt");
        fs::create_dir_all(inside.parent().unwrap()).unwrap();
        fs::write(&inside, b"x").unwrap();
        fs::write(&outside, b"y").unwrap();

        assert_eq!(
            resolve_within(&root, &inside).unwrap(),
            inside.canonicalize().unwrap()
        );
        assert_eq!(
            resolve_within(&root, &outside).unwrap_err().code,
            "outside_root"
        );

        #[cfg(unix)]
        {
            let link = root.join("escape.txt");
            std::os::unix::fs::symlink(&outside, &link).unwrap();
            assert_eq!(
                resolve_within(&root, &link).unwrap_err().code,
                "outside_root"
            );
        }
    }

    #[test]
    fn sanitize_strips_scripts_and_dangerous_links() {
        let dirty = r#"<p>Hello <strong>world</strong><script>alert(1)</script><a href="javascript:alert(1)">x</a><img src="x" onerror="y"></p>"#;
        let clean = sanitize_note_html(dirty);
        assert!(clean.contains("<strong>world</strong>"));
        assert!(!clean.contains("script"));
        assert!(!clean.contains("javascript"));
        assert!(!clean.contains("onerror"));
        assert!(!clean.contains("<img"));
        let ok = sanitize_note_html(r#"<p><a href="https://example.com">site</a></p>"#);
        assert!(ok.contains("https://example.com"));
        assert!(ok.contains("noopener"));
    }

    #[test]
    fn external_url_validation() {
        assert!(validate_external_url("https://example.com/a").is_ok());
        assert!(validate_external_url("http://example.com").is_ok());
        assert!(validate_external_url("mailto:a@b.com").is_ok());
        assert!(validate_external_url("javascript:alert(1)").is_err());
        assert!(validate_external_url("file:///etc/passwd").is_err());
        assert!(validate_external_url("https://").is_err());
    }
}
