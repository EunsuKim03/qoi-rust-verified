// Copyright (c) 2021, Dominic Szablewski - https://phoboslab.org
// SPDX-License-Identifier: MIT
// Safe Rust translation of the QOI reference implementation in ../../qoi.h.

#![forbid(unsafe_code)]

use std::fs::File;
use std::io::{Read, Write};

const HEADER_SIZE: usize = 14;
const PADDING: [u8; 8] = [0, 0, 0, 0, 0, 0, 0, 1];
const PIXELS_MAX: u32 = 400_000_000;
const OP_RGB: u8 = 0xfe;
const OP_RGBA: u8 = 0xff;
const OP_DIFF: u8 = 0x40;
const OP_LUMA: u8 = 0x80;
const OP_RUN: u8 = 0xc0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct QoiDesc {
    pub width: u32,
    pub height: u32,
    pub channels: u8,
    pub colorspace: u8,
}

impl QoiDesc {
    fn valid(&self) -> bool {
        self.width != 0
            && self.height != 0
            && self.channels >= 3
            && self.channels <= 4
            && self.colorspace <= 1
            && self.height < PIXELS_MAX / self.width
    }
}

fn color_hash(pixel: [u8; 4]) -> usize {
    (usize::from(pixel[0]) * 3
        + usize::from(pixel[1]) * 5
        + usize::from(pixel[2]) * 7
        + usize::from(pixel[3]) * 11)
        & 63
}

/// Encode pixels using the reference encoder's chunk order and size limit.
pub fn qoi_encode(data: &[u8], desc: &QoiDesc) -> Option<Vec<u8>> {
    if !desc.valid() {
        return None;
    }
    let channels = usize::from(desc.channels);
    let count = desc.width as usize * desc.height as usize;
    let pixel_length = count * channels;
    if data.len() < pixel_length {
        return None;
    }
    let max_size = count * (channels + 1) + HEADER_SIZE + PADDING.len();
    let mut bytes = vec![0; max_size];
    bytes[0..4].copy_from_slice(b"qoif");
    bytes[4..8].copy_from_slice(&desc.width.to_be_bytes());
    bytes[8..12].copy_from_slice(&desc.height.to_be_bytes());
    bytes[12] = desc.channels;
    bytes[13] = desc.colorspace;
    let mut p = HEADER_SIZE;
    let mut index = [[0u8; 4]; 64];
    let mut previous = [0, 0, 0, 255];
    let mut pixel = previous;
    let mut run = 0u8;
    let mut position = 0;
    while position < pixel_length {
        pixel[0] = data[position];
        pixel[1] = data[position + 1];
        pixel[2] = data[position + 2];
        if channels == 4 {
            pixel[3] = data[position + 3];
        }
        if pixel == previous {
            run += 1;
            if run == 62 || position == pixel_length - channels {
                bytes[p] = OP_RUN | (run - 1);
                p += 1;
                run = 0;
            }
        } else {
            if run > 0 {
                bytes[p] = OP_RUN | (run - 1);
                p += 1;
                run = 0;
            }
            let index_position = color_hash(pixel);
            if index[index_position] == pixel {
                bytes[p] = index_position as u8;
                p += 1;
            } else {
                index[index_position] = pixel;
                if pixel[3] == previous[3] {
                    let vr = pixel[0].wrapping_sub(previous[0]) as i8;
                    let vg = pixel[1].wrapping_sub(previous[1]) as i8;
                    let vb = pixel[2].wrapping_sub(previous[2]) as i8;
                    let vg_r = vr.wrapping_sub(vg);
                    let vg_b = vb.wrapping_sub(vg);
                    if vr > -3 && vr < 2 && vg > -3 && vg < 2 && vb > -3 && vb < 2 {
                        bytes[p] = OP_DIFF
                            | ((vr + 2) as u8) << 4
                            | ((vg + 2) as u8) << 2
                            | (vb + 2) as u8;
                        p += 1;
                    } else if vg_r > -9 && vg_r < 8 && vg > -33 && vg < 32 && vg_b > -9 && vg_b < 8
                    {
                        bytes[p] = OP_LUMA | (vg + 32) as u8;
                        bytes[p + 1] = ((vg_r + 8) as u8) << 4 | (vg_b + 8) as u8;
                        p += 2;
                    } else {
                        bytes[p] = OP_RGB;
                        bytes[p + 1] = pixel[0];
                        bytes[p + 2] = pixel[1];
                        bytes[p + 3] = pixel[2];
                        p += 4;
                    }
                } else {
                    bytes[p] = OP_RGBA;
                    bytes[p + 1] = pixel[0];
                    bytes[p + 2] = pixel[1];
                    bytes[p + 3] = pixel[2];
                    bytes[p + 4] = pixel[3];
                    p += 5;
                }
            }
        }
        previous = pixel;
        position += channels;
    }
    bytes[p..p + PADDING.len()].copy_from_slice(&PADDING);
    bytes.truncate(p + PADDING.len());
    Some(bytes)
}

/// Decode with the reference decoder's header checks and permissive chunk ending.
pub fn qoi_decode(data: &[u8], desc: &mut QoiDesc, channels: u8) -> Option<Vec<u8>> {
    if (channels != 0 && channels != 3 && channels != 4)
        || data.len() < HEADER_SIZE + PADDING.len()
        || data.len() > i32::MAX as usize
    {
        return None;
    }
    desc.width = u32::from_be_bytes([data[4], data[5], data[6], data[7]]);
    desc.height = u32::from_be_bytes([data[8], data[9], data[10], data[11]]);
    desc.channels = data[12];
    desc.colorspace = data[13];
    if !desc.valid() || &data[0..4] != b"qoif" {
        return None;
    }
    let channels = usize::from(if channels == 0 {
        desc.channels
    } else {
        channels
    });
    let pixel_length = desc.width as usize * desc.height as usize * channels;
    let mut pixels = vec![0; pixel_length];
    let mut index = [[0u8; 4]; 64];
    let mut pixel = [0u8, 0, 0, 255];
    let mut p = HEADER_SIZE;
    let mut run = 0u8;
    let chunks_length = data.len() - PADDING.len();
    let mut position = 0;
    while position < pixel_length {
        if run > 0 {
            run -= 1;
        } else if p < chunks_length {
            let b1 = data[p];
            p += 1;
            if b1 == OP_RGB {
                pixel[0] = data[p];
                pixel[1] = data[p + 1];
                pixel[2] = data[p + 2];
                p += 3;
            } else if b1 == OP_RGBA {
                pixel[0] = data[p];
                pixel[1] = data[p + 1];
                pixel[2] = data[p + 2];
                pixel[3] = data[p + 3];
                p += 4;
            } else if b1 & 0xc0 == 0 {
                pixel = index[usize::from(b1)];
            } else if b1 & 0xc0 == OP_DIFF {
                pixel[0] = pixel[0].wrapping_add((b1 >> 4) & 3).wrapping_sub(2);
                pixel[1] = pixel[1].wrapping_add((b1 >> 2) & 3).wrapping_sub(2);
                pixel[2] = pixel[2].wrapping_add(b1 & 3).wrapping_sub(2);
            } else if b1 & 0xc0 == OP_LUMA {
                let b2 = data[p];
                p += 1;
                let vg = (b1 & 0x3f).wrapping_sub(32);
                pixel[0] = pixel[0]
                    .wrapping_add(vg)
                    .wrapping_sub(8)
                    .wrapping_add(b2 >> 4);
                pixel[1] = pixel[1].wrapping_add(vg);
                pixel[2] = pixel[2]
                    .wrapping_add(vg)
                    .wrapping_sub(8)
                    .wrapping_add(b2 & 15);
            } else {
                run = b1 & 0x3f;
            }
            index[color_hash(pixel)] = pixel;
        }
        pixels[position] = pixel[0];
        pixels[position + 1] = pixel[1];
        pixels[position + 2] = pixel[2];
        if channels == 4 {
            pixels[position + 3] = pixel[3];
        }
        position += channels;
    }
    Some(pixels)
}

/// Create a file before encoding, returning the byte count or zero on failure.
pub fn qoi_write(filename: &str, data: &[u8], desc: &QoiDesc) -> i32 {
    let mut file = match File::create(filename) {
        Ok(file) => file,
        Err(_) => return 0,
    };
    let encoded = match qoi_encode(data, desc) {
        Some(encoded) => encoded,
        None => return 0,
    };
    let result = if file.write_all(&encoded).is_ok() && file.flush().is_ok() {
        encoded.len() as i32
    } else {
        0
    };
    drop(file);
    result
}

/// Read the known file length, close the file, and decode the bytes.
pub fn qoi_read(filename: &str, desc: &mut QoiDesc, channels: u8) -> Option<Vec<u8>> {
    let mut file = File::open(filename).ok()?;
    let size = file.metadata().ok()?.len();
    if size == 0 || size > i32::MAX as u64 {
        return None;
    }
    let mut data = vec![0; size as usize];
    let read = file.read_exact(&mut data);
    drop(file);
    if read.is_err() {
        return None;
    }
    qoi_decode(&data, desc, channels)
}
