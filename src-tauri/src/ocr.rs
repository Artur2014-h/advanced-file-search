use anyhow::{anyhow, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::models::OcrSettings;

fn hide_window(cmd: &mut Command) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = cmd;
    }
}

fn tesseract_command(settings: &OcrSettings) -> String {
    settings
        .tesseract_path
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .unwrap_or("tesseract")
        .to_string()
}

pub fn ocr_image(path: &Path, settings: &OcrSettings) -> Result<String> {
    if !settings.enabled {
        return Err(anyhow!("OCR is disabled"));
    }
    if !path.exists() {
        return Err(anyhow!("File not found: {}", path.display()));
    }
    let tesseract = tesseract_command(settings);
    let mut cmd = Command::new(&tesseract);
    cmd.arg(path)
        .arg("stdout")
        .arg("-l")
        .arg(settings.languages.trim());
    hide_window(&mut cmd);
    let output = cmd
        .output()
        .map_err(|e| anyhow!("Failed to start Tesseract ({tesseract}): {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(anyhow!("Tesseract failed: {}", stderr.trim()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// OCR a scanned PDF by rasterizing its pages with Poppler's `pdftoppm`
/// (or MuPDF's `mutool` as a fallback) and then passing each rendered PNG
/// through the local Tesseract installation.
pub fn ocr_pdf(path: &Path, settings: &OcrSettings, max_pages: u32) -> Result<String> {
    if !settings.enabled {
        return Err(anyhow!("OCR is disabled"));
    }
    if !settings.ocr_pdfs {
        return Err(anyhow!("PDF OCR is disabled in settings"));
    }
    if !path.exists() {
        return Err(anyhow!("File not found: {}", path.display()));
    }

    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_dir = std::env::temp_dir().join(format!("afs_ocr_{}_{}", std::process::id(), unique));
    std::fs::create_dir_all(&tmp_dir)?;

    let result = (|| -> Result<String> {
        let prefix = tmp_dir.join("page");
        rasterize_pdf(path, &prefix, max_pages.max(1))?;

        let mut pages: Vec<PathBuf> = std::fs::read_dir(&tmp_dir)?
            .filter_map(|entry| entry.ok().map(|e| e.path()))
            .filter(|p| {
                p.extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("png"))
                    .unwrap_or(false)
            })
            .collect();
        pages.sort_by_key(|p| page_number(p));

        if pages.is_empty() {
            return Err(anyhow!("PDF rasterizer produced no pages"));
        }

        let mut out = String::new();
        let mut last_error: Option<String> = None;
        for page in pages {
            match ocr_image(&page, settings) {
                Ok(text) if !text.trim().is_empty() => {
                    out.push_str(&text);
                    out.push('\n');
                }
                Ok(_) => {}
                Err(e) => {
                    last_error = Some(e.to_string());
                }
            }
            if out.len() > 2_000_000 {
                break;
            }
        }
        if out.trim().is_empty() {
            let detail = last_error.unwrap_or_else(|| "empty OCR result".into());
            return Err(anyhow!("No text recognized in scanned PDF ({detail})"));
        }
        Ok(out)
    })();

    let _ = std::fs::remove_dir_all(&tmp_dir);
    result
}

fn page_number(path: &Path) -> u32 {
    path.file_stem()
        .and_then(|s| s.to_str())
        .and_then(|s| s.rsplit(['-', '_']).next())
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0)
}

fn rasterize_pdf(input: &Path, prefix: &Path, max_pages: u32) -> Result<()> {
    let program = std::env::var("PDFTOPPM_PATH").unwrap_or_else(|_| "pdftoppm".to_string());

    let mut cmd = Command::new(&program);
    cmd.arg("-png")
        .arg("-r")
        .arg("150")
        .arg("-f")
        .arg("1")
        .arg("-l")
        .arg(max_pages.to_string())
        .arg(input)
        .arg(prefix);
    hide_window(&mut cmd);
    let last_err = match cmd.output() {
        Ok(o) if o.status.success() => return Ok(()),
        Ok(o) => String::from_utf8_lossy(&o.stderr).trim().to_string(),
        Err(e) => e.to_string(),
    };

    // Optional fallback: MuPDF's mutool.
    let mut cmd = Command::new("mutool");
    cmd.arg("draw")
        .arg("-F")
        .arg("png")
        .arg("-r")
        .arg("150")
        .arg("-o")
        .arg(format!("{}-%d.png", prefix.to_string_lossy()))
        .arg(input)
        .arg(format!("1-{max_pages}"));
    hide_window(&mut cmd);
    match cmd.output() {
        Ok(o) if o.status.success() => Ok(()),
        Ok(o) => Err(anyhow!(
            "PDF rasterizer failed. Install Poppler (pdftoppm) or MuPDF (mutool) and add it to PATH. {} {}",
            last_err,
            String::from_utf8_lossy(&o.stderr).trim()
        )),
        Err(e) => Err(anyhow!(
            "PDF rasterizer is not available (pdftoppm/mutool). {} {}",
            last_err,
            e
        )),
    }
}
