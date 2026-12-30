use std::fs;
use std::path::{Path, PathBuf};

use printpdf::*;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::error::CmdError;

const PAGE_WIDTH: f32 = 210.0;
const PAGE_HEIGHT: f32 = 297.0;
const MARGIN_LEFT: f32 = 16.0;
const MARGIN_TOP: f32 = 15.0;
const MARGIN_BOTTOM: f32 = 18.0;
const MAX_LINE_CHARS: usize = 108;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedFile {
    pub file_name: String,
    pub path: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PdfSection {
    pub heading: String,
    pub lines: Vec<String>,
}

fn export_dir(app: &AppHandle) -> Result<PathBuf, CmdError> {
    let dir = app
        .path()
        .download_dir()
        .or_else(|_| app.path().home_dir())
        .map_err(|error| {
            CmdError::internal(format!("No se encontró la carpeta de descargas: {error}"))
        })?;
    fs::create_dir_all(&dir)
        .map_err(|error| CmdError::internal(format!("No se pudo preparar Descargas: {error}")))?;
    Ok(dir)
}

fn sanitize_file_name(name: &str, fallback: &str) -> String {
    let mut clean: String = name
        .chars()
        .map(|character| {
            if character.is_alphanumeric() || matches!(character, '.' | '-' | '_' | ' ' | '(' | ')')
            {
                character
            } else {
                '_'
            }
        })
        .collect();
    clean = clean
        .trim_matches(|character| character == '.' || character == ' ')
        .to_string();
    if clean.is_empty() {
        clean = fallback.to_string();
    }
    clean.chars().take(150).collect()
}

fn ensure_extension(name: &str, extension: &str) -> String {
    if name
        .to_ascii_lowercase()
        .ends_with(&format!(".{extension}"))
    {
        name.to_string()
    } else {
        format!("{name}.{extension}")
    }
}

fn unique_path(dir: &Path, file_name: &str) -> PathBuf {
    let candidate = dir.join(file_name);
    if !candidate.exists() {
        return candidate;
    }
    let path = Path::new(file_name);
    let stem = path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("exportacion");
    let extension = path.extension().and_then(|value| value.to_str());
    for number in 2..2000 {
        let name = match extension {
            Some(ext) => format!("{stem} ({number}).{ext}"),
            None => format!("{stem} ({number})"),
        };
        let candidate = dir.join(name);
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(format!(
        "{stem}-{}.bin",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or(0)
    ))
}

fn save_bytes(
    app: &AppHandle,
    file_name: &str,
    fallback: &str,
    extension: &str,
    bytes: &[u8],
) -> Result<SavedFile, CmdError> {
    let dir = export_dir(app)?;
    let clean = ensure_extension(&sanitize_file_name(file_name, fallback), extension);
    let path = unique_path(&dir, &clean);
    fs::write(&path, bytes)
        .map_err(|error| CmdError::internal(format!("No se pudo guardar el archivo: {error}")))?;
    let final_name = path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or(&clean)
        .to_string();
    Ok(SavedFile {
        file_name: final_name,
        path: path.to_string_lossy().into_owned(),
    })
}

#[tauri::command]
pub fn export_csv(
    app: AppHandle,
    file_name: String,
    content: String,
) -> Result<SavedFile, CmdError> {
    let with_bom = if content.starts_with('\u{feff}') {
        content
    } else {
        format!("\u{feff}{content}")
    };
    save_bytes(&app, &file_name, "exportacion", "csv", with_bom.as_bytes())
}

fn pdf_safe(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '\n' | '\r' | '\t' => out.push(' '),
            '—' | '–' => out.push('-'),
            '→' => out.push_str("->"),
            '“' | '”' => out.push('"'),
            '‘' | '’' => out.push('\''),
            '…' => out.push_str("..."),
            value if (value as u32) <= 0xFF => out.push(value),
            _ => out.push('?'),
        }
    }
    out
}

fn wrap_text(text: &str, max_chars: usize) -> Vec<String> {
    let normalized = pdf_safe(text)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if normalized.is_empty() {
        return Vec::new();
    }
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in normalized.split(' ') {
        if word.chars().count() > max_chars {
            if !current.is_empty() {
                lines.push(std::mem::take(&mut current));
            }
            let mut chunk = String::new();
            for character in word.chars() {
                chunk.push(character);
                if chunk.chars().count() >= max_chars {
                    lines.push(std::mem::take(&mut chunk));
                }
            }
            current = chunk;
            continue;
        }
        let candidate_len =
            current.chars().count() + usize::from(!current.is_empty()) + word.chars().count();
        if candidate_len > max_chars && !current.is_empty() {
            lines.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(word);
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

fn rgb(red: u8, green: u8, blue: u8) -> Color {
    Color::Rgb(Rgb::new(
        red as f32 / 255.0,
        green as f32 / 255.0,
        blue as f32 / 255.0,
        None,
    ))
}

struct ReportWriter {
    doc: PdfDocumentReference,
    page: PdfPageIndex,
    layer: PdfLayerIndex,
    y: f32,
    body: IndirectFontRef,
    bold: IndirectFontRef,
}

impl ReportWriter {
    fn new(title: &str) -> Result<Self, CmdError> {
        let (doc, page, layer) =
            PdfDocument::new(title, Mm(PAGE_WIDTH), Mm(PAGE_HEIGHT), "Página 1");
        let body = doc
            .add_builtin_font(BuiltinFont::Helvetica)
            .map_err(|error| CmdError::internal(format!("No se pudo preparar el PDF: {error}")))?;
        let bold = doc
            .add_builtin_font(BuiltinFont::HelveticaBold)
            .map_err(|error| CmdError::internal(format!("No se pudo preparar el PDF: {error}")))?;
        Ok(Self {
            doc,
            page,
            layer,
            y: PAGE_HEIGHT - MARGIN_TOP,
            body,
            bold,
        })
    }

    fn new_page(&mut self) {
        let (page, layer) = self.doc.add_page(Mm(PAGE_WIDTH), Mm(PAGE_HEIGHT), "Página");
        self.page = page;
        self.layer = layer;
        self.y = PAGE_HEIGHT - MARGIN_TOP;
    }

    fn ensure_space(&mut self, needed: f32) {
        if self.y - needed < MARGIN_BOTTOM {
            self.new_page();
        }
    }

    fn put(&self, text: &str, size: f32, x: f32, y: f32, bold: bool, color: Color) {
        let layer = self.doc.get_page(self.page).get_layer(self.layer);
        layer.set_fill_color(color);
        if bold {
            layer.use_text(text, size, Mm(x), Mm(y), &self.bold);
        } else {
            layer.use_text(text, size, Mm(x), Mm(y), &self.body);
        }
    }

    fn title(&mut self, text: &str) {
        for line in wrap_text(text, 48) {
            self.ensure_space(11.0);
            self.put(&line, 18.0, MARGIN_LEFT, self.y, true, rgb(15, 73, 182));
            self.y -= 8.5;
        }
        self.y -= 1.0;
    }

    fn subtitle(&mut self, text: &str) {
        for line in wrap_text(text, 112) {
            self.ensure_space(6.0);
            self.put(&line, 9.0, MARGIN_LEFT, self.y, false, rgb(75, 86, 112));
            self.y -= 5.2;
        }
        self.y -= 3.0;
    }

    fn section(&mut self, heading: &str) {
        self.ensure_space(16.0);
        self.y -= 2.0;
        for line in wrap_text(heading, 82) {
            self.ensure_space(7.5);
            self.put(&line, 12.0, MARGIN_LEFT, self.y, true, rgb(6, 6, 92));
            self.y -= 6.5;
        }
        self.y -= 1.0;
    }

    fn line(&mut self, text: &str) {
        for line in wrap_text(text, MAX_LINE_CHARS) {
            self.ensure_space(6.0);
            self.put(&line, 9.3, MARGIN_LEFT, self.y, false, rgb(11, 18, 48));
            self.y -= 5.3;
        }
    }

    fn finish(mut self) -> Result<Vec<u8>, CmdError> {
        self.ensure_space(10.0);
        self.y -= 4.0;
        self.put(
            "Generado con UNITEC Hub - datos oficiales de Registro UNITEC / CEUTEC",
            8.0,
            MARGIN_LEFT,
            self.y,
            false,
            rgb(120, 130, 150),
        );
        self.doc
            .save_to_bytes()
            .map_err(|error| CmdError::internal(format!("No se pudo generar el PDF: {error}")))
    }
}

fn build_report_pdf(
    title: &str,
    subtitle: Option<&str>,
    sections: &[PdfSection],
) -> Result<Vec<u8>, CmdError> {
    let mut writer = ReportWriter::new(title)?;
    writer.title(title);
    if let Some(subtitle) = subtitle {
        if !subtitle.trim().is_empty() {
            writer.subtitle(subtitle);
        }
    }
    for section in sections {
        writer.section(&section.heading);
        for line in &section.lines {
            if line.trim().is_empty() {
                writer.y -= 2.5;
            } else {
                writer.line(line);
            }
        }
    }
    writer.finish()
}

#[tauri::command]
pub fn export_pdf(
    app: AppHandle,
    file_name: String,
    title: String,
    subtitle: Option<String>,
    sections: Vec<PdfSection>,
) -> Result<SavedFile, CmdError> {
    let bytes = build_report_pdf(&title, subtitle.as_deref(), &sections)?;
    save_bytes(&app, &file_name, "reporte", "pdf", &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_and_sanitizes_pdf_text() {
        let wrapped = wrap_text("CÁLCULO DIFERENCIAL — materia con un nombre bastante largo que debe partirse en varias líneas para que quepa en la página sin salirse del margen", 40);
        assert!(wrapped.len() > 1);
        assert!(wrapped.iter().all(|line| line.chars().count() <= 40));
        assert!(wrapped[0].contains("CÁLCULO"));
        assert!(!wrapped.join(" ").contains('—'));
        assert_eq!(wrap_text("   ", 10), Vec::<String>::new());
    }

    #[test]
    fn sanitizes_and_extends_file_names() {
        assert_eq!(
            sanitize_file_name("../historial?.csv", "reporte"),
            "_historial_.csv"
        );
        assert_eq!(ensure_extension("historial", "pdf"), "historial.pdf");
        assert_eq!(ensure_extension("historial.PDF", "pdf"), "historial.PDF");
    }

    #[test]
    fn builds_a_valid_pdf_document() {
        let sections = vec![
            PdfSection {
                heading: "Periodo 2026-2".into(),
                lines: vec![
                    "MAT301 · CÁLCULO DIFERENCIAL · Nota 88.00 · UV 4 · APB".into(),
                    "Una línea muy larga ".repeat(20),
                ],
            },
            PdfSection {
                heading: "Periodo 2026-1".into(),
                lines: vec!["INF204 · PROGRAMACIÓN ORIENTADA A OBJETOS · Nota 94.00".into()],
            },
        ];
        let bytes = build_report_pdf(
            "Historial Académico",
            Some("Estudiante de Prueba · Cuenta 20231234 · Ingeniería en Sistemas"),
            &sections,
        )
        .expect("pdf");
        assert!(bytes.starts_with(b"%PDF"));
        assert!(bytes.len() > 2000);
    }
}
