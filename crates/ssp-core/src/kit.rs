//! The recovery kit: one printable A4 page with the device secret key.
//!
//! The PDF is written by hand, because it needs only the built-in fonts and filled rectangles.

use crate::{Error, Result, SecretText, recovery::SecretKey};
use qrcode::{Color, EcLevel, QrCode};
use std::io::Write;
use zeroize::Zeroizing;

/// A4 in points.
const PAGE_WIDTH: u32 = 595;
const PAGE_HEIGHT: u32 = 842;
const MARGIN: u32 = 64;
/// Size of one module of the QR code, and the side of the square it is centred in.
const MODULE: u32 = 5;
const QR_AREA: u32 = 165;
/// Enough for the whole file, so the key is never left behind in a smaller buffer.
const CAPACITY: usize = 64 * 1024;

const HELVETICA: &str = "F1";
const BOLD: &str = "F2";
const COURIER: &str = "F3";

/// The recovery kit as a PDF file. `created_at` is in milliseconds since 1970.
///
/// The result holds the secret key, so save it only where the user asks. Fails only when the QR
/// code or the page cannot be written.
pub fn recovery_kit_pdf(secret_key: &SecretKey, created_at: i64) -> Result<Zeroizing<Vec<u8>>> {
    let content = page(&secret_key.to_text(), created_at)?;

    let mut pdf = Zeroizing::new(Vec::with_capacity(CAPACITY));
    let mut offsets = Vec::new();
    pdf.extend_from_slice(b"%PDF-1.4\n");

    let font = |name: &str| {
        format!("<< /Type /Font /Subtype /Type1 /BaseFont /{name} /Encoding /WinAnsiEncoding >>")
            .into_bytes()
    };
    let mut stream = Zeroizing::new(Vec::with_capacity(content.len() + 64));
    write!(stream, "<< /Length {} >>\nstream\n", content.len()).map_err(written)?;
    stream.extend_from_slice(&content);
    stream.extend_from_slice(b"endstream");

    let page_object = format!(
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {PAGE_WIDTH} {PAGE_HEIGHT}] \
         /Resources << /Font << /{HELVETICA} 4 0 R /{BOLD} 5 0 R /{COURIER} 6 0 R >> >> \
         /Contents 7 0 R >>"
    );
    let objects: [&[u8]; 8] = [
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        page_object.as_bytes(),
        &font("Helvetica"),
        &font("Helvetica-Bold"),
        &font("Courier"),
        &stream,
        b"<< /Title (Secret Sparrow recovery kit) >>",
    ];

    for (number, object) in (1..).zip(objects) {
        offsets.push(pdf.len());
        write!(pdf, "{number} 0 obj\n").map_err(written)?;
        pdf.extend_from_slice(object);
        pdf.extend_from_slice(b"\nendobj\n");
    }

    // Each entry of the table is exactly 20 bytes long.
    let table = pdf.len();
    let size = offsets.len() + 1;
    write!(pdf, "xref\n0 {size}\n0000000000 65535 f \n").map_err(written)?;
    for offset in offsets {
        write!(pdf, "{offset:010} 00000 n \n").map_err(written)?;
    }
    write!(pdf, "trailer\n<< /Size {size} /Root 1 0 R /Info 8 0 R >>\nstartxref\n{table}\n%%EOF\n")
        .map_err(written)?;

    Ok(pdf)
}

/// The drawing commands of the page. Heights count from the bottom edge.
fn page(key: &SecretText, created_at: i64) -> Result<Zeroizing<Vec<u8>>> {
    let mut out = Page(Zeroizing::new(Vec::with_capacity(CAPACITY / 2)));
    let right = PAGE_WIDTH - MARGIN;
    let width = right - MARGIN;

    out.fill_gray("0.1")?;
    out.text(BOLD, 24, MARGIN, 766, "Secret Sparrow recovery kit")?;
    out.text(HELVETICA, 11, MARGIN, 744, &format!("Created on {}", date(created_at)))?;
    out.rule(728)?;

    out.text(BOLD, 13, MARGIN, 700, "Secret key")?;
    // The first line holds the prefix and four groups, the second the other four.
    let (first, second) = key.expose().split_at_checked(24).unwrap_or((key.expose(), ""));
    out.text(COURIER, 22, MARGIN, 668, first)?;
    out.text(COURIER, 22, MARGIN, 640, second.trim_start_matches('-'))?;

    out.qr_code(key, MARGIN, 450)?;
    let beside = MARGIN + QR_AREA + 24;
    out.text(HELVETICA, 11, beside, 556, "The QR code holds the same secret key.")?;
    out.text(HELVETICA, 11, beside, 540, "Scan it only with a device you trust.")?;

    out.text(BOLD, 13, MARGIN, 418, "Master password (write it by hand)")?;
    out.frame(MARGIN, 340, width, 64)?;
    out.text(HELVETICA, 10, MARGIN, 324, "With it written here, keep this sheet locked away.")?;
    out.rule(304)?;

    out.text(BOLD, 13, MARGIN, 276, "Keep it safe")?;
    let keep = [
        "Print this page and keep it somewhere safe, away from your computer.",
        "Do not store it online: no cloud drive, no email, no photo.",
        "Without this key and the master password, a backup cannot be opened.",
    ];
    for (line, y) in keep.iter().zip([254, 236, 218]) {
        out.text(HELVETICA, 11, MARGIN, y, line)?;
    }

    out.text(BOLD, 13, MARGIN, 182, "How to restore")?;
    let restore = [
        "1.  Install and open the Secret Sparrow app.",
        "2.  Choose Restore from a backup.",
        "3.  Pick the backup file.",
        "4.  Enter this secret key and your master password.",
    ];
    for (line, y) in restore.iter().zip([160, 142, 124, 106]) {
        out.text(HELVETICA, 11, MARGIN, y, line)?;
    }

    Ok(out.0)
}

struct Page(Zeroizing<Vec<u8>>);

impl Page {
    fn fill_gray(&mut self, gray: &str) -> Result<()> {
        writeln!(self.0, "{gray} g").map_err(written)
    }

    /// One line of text. Only plain ASCII is passed in, so only the PDF's own marks are escaped.
    fn text(&mut self, font: &str, size: u32, x: u32, y: u32, text: &str) -> Result<()> {
        write!(self.0, "BT /{font} {size} Tf {x} {y} Td (").map_err(written)?;
        for byte in text.bytes() {
            if matches!(byte, b'(' | b')' | b'\\') {
                self.0.push(b'\\');
            }
            self.0.push(byte);
        }

        writeln!(self.0, ") Tj ET").map_err(written)
    }

    /// A thin line across the page.
    fn rule(&mut self, y: u32) -> Result<()> {
        let right = PAGE_WIDTH - MARGIN;
        writeln!(self.0, "0.7 G 0.75 w {MARGIN} {y} m {right} {y} l S").map_err(written)
    }

    /// An empty box.
    fn frame(&mut self, x: u32, y: u32, width: u32, height: u32) -> Result<()> {
        writeln!(self.0, "0.45 G 1 w {x} {y} {width} {height} re S").map_err(written)
    }

    /// The QR code of the key, centred in a square whose lower left corner is given. The white
    /// page around it is its quiet zone.
    fn qr_code(&mut self, key: &SecretText, x: u32, y: u32) -> Result<()> {
        let failed = || Error::invalid("the QR code could not be made");
        let code =
            QrCode::with_error_correction_level(key.expose(), EcLevel::Q).map_err(|_| failed())?;
        let side = u32::try_from(code.width()).map_err(|_| failed())?;
        let size = side.checked_mul(MODULE).filter(|size| *size <= QR_AREA).ok_or_else(failed)?;
        let top = y + (QR_AREA + size) / 2;

        let modules = Zeroizing::new(
            code.to_colors().into_iter().map(|color| color == Color::Dark).collect::<Vec<bool>>(),
        );
        self.fill_gray("0")?;
        for (row, line) in (1..).zip(modules.chunks(code.width().max(1))) {
            let mut column = 0;
            // Neighbouring dark modules become one rectangle, so no seams show between them.
            for run in line.chunk_by(|left, right| left == right) {
                let length = u32::try_from(run.len()).map_err(|_| failed())?;
                if run.first() == Some(&true) {
                    let (left, bottom) = (x + column * MODULE, top - row * MODULE);
                    writeln!(self.0, "{left} {bottom} {} {MODULE} re", length * MODULE)
                        .map_err(written)?;
                }
                column += length;
            }
        }
        writeln!(self.0, "f").map_err(written)?;

        self.fill_gray("0.1")
    }
}

/// The UTC day of a time in milliseconds since 1970, as YYYY-MM-DD.
fn date(milliseconds: i64) -> String {
    // Howard Hinnant's civil_from_days: count from 1 March of year 0 in 400 year eras, so the
    // leap day is always the last day of a year.
    let days = milliseconds.div_euclid(86_400_000) + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = (month_from_march + 2) % 12 + 1;
    let year = year_of_era + era * 400 + i64::from(month <= 2);

    format!("{year:04}-{month:02}-{day:02}")
}

fn written(source: std::io::Error) -> Error {
    Error::io("writing the recovery kit", source)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_follow_the_calendar() {
        for (seconds, expected) in [
            (0, "1970-01-01"),
            (-1, "1969-12-31"),
            (951_782_400, "2000-02-29"),
            (1_735_689_599, "2024-12-31"),
            (1_735_689_600, "2025-01-01"),
            (4_107_542_400, "2100-03-01"),
        ] {
            assert_eq!(date(seconds * 1000), expected);
        }
    }

    #[test]
    fn the_cross_reference_table_points_at_the_objects() {
        let key = SecretKey::random().unwrap();
        let pdf = recovery_kit_pdf(&key, 0).unwrap();
        let text = std::str::from_utf8(&pdf).unwrap();

        let (_, tail) = text.rsplit_once("startxref\n").unwrap();
        let start: usize = tail.lines().next().unwrap().parse().unwrap();
        let table = text.get(start..).unwrap();
        assert!(table.starts_with("xref\n0 9\n"));

        let entries: Vec<&str> = table.lines().skip(3).take(8).collect();
        for (number, entry) in (1..).zip(entries) {
            let offset: usize = entry[..10].parse().unwrap();
            assert!(text[offset..].starts_with(&format!("{number} 0 obj\n")));
        }

        let (_, stream) = text.split_once("/Length ").unwrap();
        let (length, stream) = stream.split_once(" >>\nstream\n").unwrap();
        let (content, _) = stream.split_once("endstream").unwrap();
        assert_eq!(content.len(), length.parse::<usize>().unwrap());
        assert!(pdf.len() <= CAPACITY, "the buffer moved and left a copy of the key");
    }

    #[test]
    fn the_whole_key_is_printed_on_two_lines() {
        let key = SecretKey::random().unwrap();
        let printed = key.to_text();
        let pdf = recovery_kit_pdf(&key, 0).unwrap();
        let text = std::str::from_utf8(&pdf).unwrap();

        let lines: Vec<&str> = text
            .lines()
            .filter(|line| line.starts_with("BT /F3 "))
            .filter_map(|line| line.split_once('(')?.1.split_once(')').map(|(shown, _)| shown))
            .collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines.join("-"), printed.expose());
    }
}
