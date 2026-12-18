fn minimal_pdf() -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R >>".to_string(),
        "<< /Length 28 >>\nstream\n1 0 0 RG 10 10 m 190 90 l S\nendstream".to_string(),
    ];
    let mut pdf = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    for (i, obj) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.push_str(&format!("{} 0 obj\n{}\nendobj\n", i + 1, obj));
    }
    let xref_offset = pdf.len();
    pdf.push_str(&format!("xref\n0 {}\n", objects.len() + 1));
    pdf.push_str("0000000000 65535 f \n");
    for offset in &offsets {
        pdf.push_str(&format!("{offset:010} 00000 n \n"));
    }
    pdf.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
        objects.len() + 1,
        xref_offset
    ));
    pdf.into_bytes()
}

#[test]
fn pdfium_renders_a_minimal_pdf_page() {
    let bytes = minimal_pdf();
    let count = co_learn::pdf::page_count(&bytes).expect("bundled PDFium should load the PDF");
    assert_eq!(count, 1);
    let image = co_learn::pdf::render_page(&bytes, 0, 1.0).expect("page should render");
    assert!(image.width > 0 && image.height > 0);
    assert_eq!(image.rgba.len(), (image.width * image.height * 4) as usize);
    assert!(co_learn::pdf::render_page(&bytes, 5, 1.0).is_err());
    assert!(co_learn::pdf::page_count(b"").is_err());
    assert!(co_learn::pdf::page_count(b"not a pdf").is_err());
}
