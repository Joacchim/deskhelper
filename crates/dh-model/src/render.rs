use dh_types::{Image, Snapshot};

const OPEN: &str = "<<<DATA";
const CLOSE: &str = "DATA>>>";

fn clean(text: &str) -> String {
    text.replace(OPEN, "").replace(CLOSE, "").replace(['\n', '\r'], " ")
}

/// Text from the screen, wrapped so the model reads it as data (D10).
pub fn data_block(title: &str, lines: &[String]) -> String {
    let mut out = format!("{title}\n{OPEN}\n");
    for line in lines {
        out.push_str(&clean(line));
        out.push('\n');
    }
    out.push_str(CLOSE);
    out
}

/// The snapshot as the model sees it: one line per element, never a value (D6, D29).
pub fn snapshot_block(snapshot: &Snapshot) -> String {
    let mut lines = vec![format!("window: {} ({})", snapshot.window_title, snapshot.process_name)];
    for e in &snapshot.elements {
        let r = e.rect;
        lines.push(format!(
            "ref={} type={:?} name=\"{}\" enabled={} filled={:?} rect=[{},{},{},{}]{}{}{}",
            e.id,
            e.control_type,
            e.name,
            e.enabled,
            e.filled,
            r.left,
            r.top,
            r.right,
            r.bottom,
            if e.on_screen() { "" } else { " offscreen" },
            if e.editable { " editable" } else { "" },
            if e.focused { " focused" } else { "" }
        ));
    }
    data_block("Screen elements:", &lines)
}

/// The image as PNG bytes.
pub fn png_bytes(image: &Image) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, image.width, image.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&image.rgba).map_err(|e| e.to_string())?;
    }
    Ok(out)
}
