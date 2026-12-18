//! PDF rendering through bundled PDFium binaries.
//!
//! The library is resolved from `CO_LEARN_PDFIUM_DIR`, bundled app resources, or the repository
//! `assets/pdfium/<platform>/` folder for development. When PDFium is unavailable, calls return a
//! structured error so the UI can offer "Open with system" instead of crashing.

use crate::models::{AppError, AppResult, PdfPageImage};
use pdfium_render::prelude::{PdfRenderConfig, Pdfium};
use std::path::PathBuf;
use std::sync::OnceLock;

static PDFIUM: OnceLock<Result<Pdfium, String>> = OnceLock::new();

fn platform_dir() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows-x64"
    } else if cfg!(target_os = "macos") {
        "macos-universal"
    } else {
        "linux-x64"
    }
}

fn library_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "pdfium.dll"
    } else if cfg!(target_os = "macos") {
        "libpdfium.dylib"
    } else {
        "libpdfium.so"
    }
}

fn library_candidates() -> Vec<PathBuf> {
    let name = library_name();
    let sub = platform_dir();
    let mut candidates = Vec::new();
    if let Ok(dir) = std::env::var("CO_LEARN_PDFIUM_DIR") {
        candidates.push(PathBuf::from(dir).join(name));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(exe_dir) = exe.parent()
    {
        candidates.push(
            exe_dir
                .join("resources")
                .join("pdfium")
                .join(sub)
                .join(name),
        );
        candidates.push(exe_dir.join("pdfium").join(sub).join(name));
        candidates.push(exe_dir.join("assets").join("pdfium").join(sub).join(name));
    }
    candidates.push(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join("pdfium")
            .join(sub)
            .join(name),
    );
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("assets").join("pdfium").join(sub).join(name));
    }
    candidates
}

fn pdfium() -> AppResult<&'static Pdfium> {
    let result = PDFIUM.get_or_init(|| {
        let mut attempted = Vec::new();
        for path in library_candidates() {
            if path.is_file() {
                match Pdfium::bind_to_library(&path) {
                    Ok(bindings) => return Ok(Pdfium::new(bindings)),
                    Err(error) => attempted.push(format!("{}: {error}", path.display())),
                }
            }
        }
        if attempted.is_empty() {
            Err("PDFium library was not found in the bundled resources.".to_string())
        } else {
            Err(format!(
                "PDFium could not be loaded ({})",
                attempted.join("; ")
            ))
        }
    });
    match result {
        Ok(pdfium) => Ok(pdfium),
        Err(_) => Err(AppError::new(
            "pdf_unavailable",
            "The PDF viewer is not available. You can open this file with the system app instead.",
        )),
    }
}

fn empty_pdf() -> AppError {
    AppError::new("invalid_pdf", "The PDF file is empty.")
}

pub fn page_count(bytes: &[u8]) -> AppResult<usize> {
    if bytes.is_empty() {
        return Err(empty_pdf());
    }
    if bytes.len() > 64 * 1024 * 1024 {
        return Err(AppError::new(
            "pdf_too_large",
            "The PDF file is too large to preview.",
        ));
    }
    let pdfium = pdfium()?;
    let document = pdfium
        .load_pdf_from_byte_slice(bytes, None)
        .map_err(|_| AppError::new("invalid_pdf", "The PDF file could not be opened."))?;
    let count = document.pages().len() as usize;
    if count == 0 {
        return Err(AppError::new("invalid_pdf", "The PDF file has no pages."));
    }
    Ok(count)
}

pub fn render_page(bytes: &[u8], page_index: usize, scale: f32) -> AppResult<PdfPageImage> {
    if bytes.is_empty() {
        return Err(empty_pdf());
    }
    if bytes.len() > 64 * 1024 * 1024 {
        return Err(AppError::new(
            "pdf_too_large",
            "The PDF file is too large to preview.",
        ));
    }
    let pdfium = pdfium()?;
    let document = pdfium
        .load_pdf_from_byte_slice(bytes, None)
        .map_err(|_| AppError::new("invalid_pdf", "The PDF file could not be opened."))?;
    let pages = document.pages();
    let page = pages
        .get(page_index as i32)
        .map_err(|_| AppError::new("pdf_page", "That PDF page does not exist."))?;
    let safe_scale = if scale.is_finite() {
        scale.clamp(0.25, 4.0)
    } else {
        1.0
    };
    let config = PdfRenderConfig::new()
        .scale_page_by_factor(safe_scale)
        .set_maximum_width(4096)
        .set_maximum_height(4096);
    let bitmap = page
        .render_with_config(&config)
        .map_err(|_| AppError::new("pdf_render", "The PDF page could not be rendered."))?;
    let width = bitmap.width() as u32;
    let height = bitmap.height() as u32;
    let rgba = bitmap.as_rgba_bytes();
    if rgba.len() != (width as usize) * (height as usize) * 4 {
        return Err(AppError::new(
            "pdf_render",
            "The PDF page produced invalid image data.",
        ));
    }
    Ok(PdfPageImage {
        width,
        height,
        rgba,
    })
}
