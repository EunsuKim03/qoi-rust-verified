//! Convert between PNG and QOI, as the reference `qoiconv.c` does.

use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::process::exit;

use qoi::{qoi_read, qoi_write, QoiDesc};

struct Image {
    pixels: Vec<u8>,
    width: u32,
    height: u32,
    channels: u8,
}

/// Decode a PNG to 8-bit RGB, or to RGBA for every other color type, as `stbi_load` does.
fn read_png(path: &str) -> Option<Image> {
    let file = BufReader::new(File::open(path).ok()?);
    let mut decoder = png::Decoder::new_with_limits(file, png::Limits { bytes: usize::MAX });
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let mut buffer = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buffer).ok()?;
    buffer.truncate(info.buffer_size());
    let (pixels, channels) = match info.color_type {
        png::ColorType::Rgb => (buffer, 3),
        png::ColorType::Rgba => (buffer, 4),
        png::ColorType::Grayscale => (buffer.iter().flat_map(|&g| [g, g, g, 255]).collect(), 4),
        png::ColorType::GrayscaleAlpha => {
            (buffer.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(), 4)
        }
        png::ColorType::Indexed => return None,
    };
    Some(Image { pixels, width: info.width, height: info.height, channels })
}

fn write_png(path: &str, image: &Image) -> Result<(), Box<dyn std::error::Error>> {
    let mut encoder = png::Encoder::new(BufWriter::new(File::create(path)?), image.width, image.height);
    encoder.set_color(if image.channels == 3 { png::ColorType::Rgb } else { png::ColorType::Rgba });
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&image.pixels)?;
    writer.finish()?;
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        println!("Usage: qoiconv <infile> <outfile>");
        println!("Examples:");
        println!("  qoiconv input.png output.qoi");
        println!("  qoiconv input.qoi output.png");
        exit(1);
    }
    let (input, output) = (&args[1], &args[2]);

    let image = if input.ends_with(".png") {
        read_png(input)
    } else if input.ends_with(".qoi") {
        let mut desc = QoiDesc::default();
        qoi_read(input, &mut desc, 0).map(|pixels| Image {
            pixels,
            width: desc.width,
            height: desc.height,
            channels: desc.channels,
        })
    } else {
        None
    };
    let Some(image) = image else {
        println!("Couldn't load/decode {input}");
        exit(1);
    };

    let encoded = if output.ends_with(".png") {
        write_png(output, &image).is_ok()
    } else if output.ends_with(".qoi") {
        let desc = QoiDesc { width: image.width, height: image.height, channels: image.channels, colorspace: 0 };
        qoi_write(output, &image.pixels, &desc) != 0
    } else {
        false
    };
    if !encoded {
        println!("Couldn't write/encode {output}");
        exit(1);
    }
}
