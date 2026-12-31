//! Nintendo Switch (Tegra X1) "block linear" texture layout.
//!
//! Data is tiled into 64-byte x 8-row GOBs, which are stacked vertically into
//! blocks of `gobs_per_block` GOBs. Unity stores log2(`gobs_per_block`) in
//! bytes 8..12 of `m_PlatformBlob`; an empty blob means the texture is linear.

use super::{TextureLayout, block_layout};

const GOB_WIDTH: usize = 64;
const GOB_HEIGHT: usize = 8;
const GOB_SIZE: usize = GOB_WIDTH * GOB_HEIGHT;

pub fn unswizzle(texture: &TextureLayout) -> Result<Option<Vec<u8>>, String> {
    if texture.platform_blob.is_empty() {
        return Ok(None);
    }
    let log2_gobs = texture
        .platform_blob
        .get(8..12)
        .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
        .ok_or_else(|| format!("Switch platform blob too short ({} bytes)", texture.platform_blob.len()))?;
    if log2_gobs > 5 {
        return Err(format!("unexpected Switch block height 2^{}", log2_gobs));
    }
    let (block_w, block_h, bytes_per_block) = block_layout(texture.format)
        .filter(|&(_, _, bpb)| bpb.is_power_of_two())
        .ok_or_else(|| format!("unswizzling texture format {} on Switch is not supported", texture.format))?;

    let gobs_per_block = 1usize << log2_gobs;
    let blocks_x = texture.width.div_ceil(block_w);
    let blocks_y = texture.height.div_ceil(block_h);
    let row_bytes = blocks_x * bytes_per_block;
    let gobs_x = row_bytes.div_ceil(GOB_WIDTH);
    let block_row_size = gobs_x * gobs_per_block * GOB_SIZE;

    let mut out = vec![0u8; row_bytes * blocks_y];
    for y in 0..blocks_y {
        let block_row = y / (GOB_HEIGHT * gobs_per_block);
        let gob_y = (y / GOB_HEIGHT) % gobs_per_block;
        let yy = y % GOB_HEIGHT;
        for x in (0..row_bytes).step_by(bytes_per_block) {
            let xx = x % GOB_WIDTH;
            let src = block_row * block_row_size
                + (x / GOB_WIDTH) * gobs_per_block * GOB_SIZE
                + gob_y * GOB_SIZE
                + (xx / 32) * 256
                + (yy / 2) * 64
                + ((xx % 32) / 16) * 32
                + (yy % 2) * 16
                + (xx % 16);
            let block = texture
                .data
                .get(src..src + bytes_per_block)
                .ok_or("Switch texture data is smaller than its swizzled layout")?;
            let dst = y * row_bytes + x;
            out[dst..dst + bytes_per_block].copy_from_slice(block);
        }
    }
    Ok(Some(out))
}
