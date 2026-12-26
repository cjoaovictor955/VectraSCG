//! PNGs limitados em dimensão e memória, compartilhados pelo preview e captura Android.
use eframe::egui::ColorImage;
use std::io::Cursor;

pub(crate) const MAX_PIXELS: usize = 16_777_216;
const MAX_DECODED_BYTES: usize = 64 * 1024 * 1024;

pub(crate) fn encode_rgba(image: &ColorImage) -> Result<Vec<u8>, String> {
    let [width, height] = image.size;
    let count = width
        .checked_mul(height)
        .filter(|count| *count > 0 && *count <= MAX_PIXELS)
        .ok_or("Dimensão da interface excedida.")?;
    if image.pixels.len() != count {
        return Err("Quantidade de pixels incompatível com a dimensão da interface.".into());
    }
    // eframe habilita bytemuck: a API segura expõe os mesmos bytes RGBA sem
    // duplicar o framebuffer (até 64 MiB) para cada pedido de preview.
    let pixels = image.as_raw();
    let mut output = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut output, width as u32, height as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .map_err(|e| e.to_string())?
            .write_image_data(pixels)
            .map_err(|e| e.to_string())?;
    }
    Ok(output)
}

pub(crate) fn validate_png(bytes: &[u8], cancelled: &dyn Fn() -> bool) -> Result<(), String> {
    let invalid = || "O Android não retornou uma imagem PNG completa e válida.".to_owned();
    if cancelled() {
        return Err("Captura cancelada.".into());
    }
    let mut reader = png::Decoder::new_with_limits(
        Cursor::new(bytes),
        png::Limits {
            bytes: MAX_DECODED_BYTES,
        },
    )
    .read_info()
    .map_err(|_| invalid())?;
    let info = reader.info();
    if u64::from(info.width) * u64::from(info.height) > MAX_PIXELS as u64
        || reader
            .output_buffer_size()
            .is_none_or(|size| size > MAX_DECODED_BYTES)
    {
        return Err("Imagem Android excede o limite de dimensão ou memória.".into());
    }
    // Valida dados e CRC linha a linha sem alocar uma segunda imagem inteira.
    loop {
        if cancelled() {
            return Err("Captura cancelada.".into());
        }
        if reader.next_row().map_err(|_| invalid())?.is_none() {
            break;
        }
    }
    reader.finish().map_err(|_| invalid())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Color32;
    #[test]
    fn complete_pngs_are_preserved_and_corrupt_or_truncated_images_are_rejected() {
        let image = ColorImage::new([2, 1], vec![Color32::from_rgb(0, 255, 128), Color32::WHITE]);
        let bytes = encode_rgba(&image).unwrap();
        assert!(validate_png(&bytes, &|| false).is_ok());
        assert!(
            validate_png(&bytes, &|| true)
                .unwrap_err()
                .contains("cancelada")
        );
        for end in [8, bytes.len() / 2, bytes.len() - 12] {
            assert!(validate_png(&bytes[..end], &|| false).is_err());
        }
        let mut corrupt = bytes.clone();
        let data = corrupt.windows(4).position(|tag| tag == b"IDAT").unwrap() + 4;
        corrupt[data] ^= 0x80;
        assert!(validate_png(&corrupt, &|| false).is_err());
    }
    #[test]
    fn invalid_renderer_dimensions_and_pixel_counts_do_not_allocate_large_images() {
        let mut image = ColorImage::new([1, 1], vec![Color32::WHITE]);
        for size in [[0, 0], [MAX_PIXELS + 1, 1], [2, 2]] {
            image.size = size;
            assert!(encode_rgba(&image).is_err());
        }
    }
}
