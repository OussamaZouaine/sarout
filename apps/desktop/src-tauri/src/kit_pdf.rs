//! The emergency kit as a one-page PDF, written by hand: a few lines of text in the fonts every
//! reader has need no library. Text is ASCII only, which those fonts' default encoding covers.

use std::fmt::Write;

use zeroize::Zeroizing;

#[derive(Clone, Copy)]
enum Style {
    Title,
    Heading,
    Body,
    Key,
}

const MARGIN: u32 = 56;

/// A4. `date` is shown as given.
pub fn render(kit: &str, date: &str) -> Zeroizing<Vec<u8>> {
    use Style::{Body, Heading, Key, Title};

    // Each entry: the gap above it in points, its style and its text.
    let lines: &[(u32, Style, &str)] = &[
        (0, Title, "Sarout Emergency Kit"),
        (20, Body, &format!("Created {date}")),
        (40, Heading, "Secret Key"),
        (30, Key, kit),
        (
            48,
            Heading,
            "Master password (write it by hand, or leave blank)",
        ),
        (
            36,
            Body,
            "_______________________________________________________________",
        ),
        (48, Heading, "Getting back in on a new PC"),
        (22, Body, "1. Install Sarout."),
        (
            18,
            Body,
            "2. On the first screen, choose \"Restore from a backup\" and pick your backup file.",
        ),
        (
            18,
            Body,
            "3. When Sarout asks, type the Secret Key above and your master password.",
        ),
        (
            18,
            Body,
            "    Use the master password you had when the backup was made.",
        ),
        (
            40,
            Heading,
            "Windows Hello stopped working (PIN reset, new fingerprint reader)",
        ),
        (
            22,
            Body,
            "If Sarout asks for your Secret Key, type it with your master password.",
        ),
        (
            18,
            Body,
            "If it asks only for your password, choose \"Use your emergency kit instead\".",
        ),
        (40, Heading, "Keep it safe"),
        (
            22,
            Body,
            "- Print this page, then delete the PDF file and empty the Recycle Bin.",
        ),
        (
            18,
            Body,
            "- Store the paper where you keep your passport. Do not email it or photograph it.",
        ),
        (
            18,
            Body,
            "- Anyone with this page, your vault or backup file and your master password can",
        ),
        (18, Body, "  read your passwords."),
        (40, Heading, "This page does not contain your passwords"),
        (
            22,
            Body,
            "Make a backup in Settings and keep it on another drive. Without that backup",
        ),
        (
            18,
            Body,
            "or your old PC, this page alone cannot bring your passwords back.",
        ),
    ];

    let mut content = Zeroizing::new(String::with_capacity(4096));
    let mut y = 842 - MARGIN - 20;
    for &(gap, style, text) in lines {
        y -= gap;
        let (font, size) = match style {
            Title => ("F2", 24),
            Heading => ("F2", 12),
            Body => ("F1", 11),
            Key => ("F3", 15),
        };
        let _ = write!(content, "BT /{font} {size} Tf {MARGIN} {y} Td (");
        for c in text.chars() {
            if matches!(c, '(' | ')' | '\\') {
                content.push('\\');
            }
            content.push(if c == ' ' || c.is_ascii_graphic() {
                c
            } else {
                '?'
            });
        }
        content.push_str(") Tj ET\n");
    }

    let font = |name| format!("<< /Type /Font /Subtype /Type1 /BaseFont /{name} >>");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Resources \
         << /Font << /F1 5 0 R /F2 6 0 R /F3 7 0 R >> >> >>"
            .to_owned(),
        // Object 4 is the page's content, written below.
        String::new(),
        font("Helvetica"),
        font("Helvetica-Bold"),
        font("Courier-Bold"),
    ];

    // Sized up front so no copy of the Secret Key is left behind by a reallocation.
    let mut pdf = Zeroizing::new(Vec::with_capacity(content.len() + 2048));
    pdf.extend_from_slice(b"%PDF-1.4\n");
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        if i == 3 {
            pdf.extend_from_slice(format!("<< /Length {} >>\nstream\n", content.len()).as_bytes());
            pdf.extend_from_slice(content.as_bytes());
            pdf.extend_from_slice(b"endstream");
        } else {
            pdf.extend_from_slice(object.as_bytes());
        }
        pdf.extend_from_slice(b"\nendobj\n");
    }
    let xref = pdf.len();
    let size = objects.len() + 1;
    pdf.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f \n").as_bytes());
    for offset in offsets {
        pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    pdf
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holds_the_key_and_points_at_every_object() {
        let kit = "SR1-AAAAA-BBBBB-CCCCC-DDDDD-EEEEE-FFFFF";
        let pdf = render(kit, "2026-01-31 (test)");
        // All ASCII, so text offsets are byte offsets.
        let text = std::str::from_utf8(&pdf).unwrap();
        assert!(text.starts_with("%PDF-1.4"));
        assert!(text.contains(&format!("({kit}) Tj")));
        assert!(text.contains("2026-01-31 \\(test\\)"));

        let start: usize = text
            .split("startxref\n")
            .nth(1)
            .unwrap()
            .lines()
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert!(text[start..].starts_with("xref"));
        for (i, entry) in text[start..].lines().skip(3).take(7).enumerate() {
            let offset: usize = entry[..10].parse().unwrap();
            assert!(text[offset..].starts_with(&format!("{} 0 obj", i + 1)));
        }
    }
}
