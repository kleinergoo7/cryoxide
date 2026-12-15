//! Shared Bevy image upload helpers (mip chain + REPEAT sampler).
//!
//! Used by world/material presentation and the frontend shell;
//! kept subsystem-neutral so neither owns the other.

use bevy::prelude::*;
use crate::world_mesh;

/// Upload an RGBA8 texture with a synthesised mip chain and a
/// REPEAT sampler. Bevy's default sampler clamps to edge, which
/// (with world-scale terrain UVs in the thousands) sampled only
/// border texels and flattened the terrain to one colour in
/// screenshots; the loader decodes level 0 only, so mips are
/// box-generated here. `Image::new` validates level-0 size against
/// the buffer, so construct with level 0 then swap in the full
/// chain (the same post-hoc mutation Bevy's own DDS loader makes).
pub(crate) fn make_image(
    images: &mut Assets<Image>,
    tex: &(u32, u32, Vec<u8>),
    srgb: bool,
) -> Handle<Image> {
    let levels = world_mesh::mip_chain(&tex.2, tex.0, tex.1);
    let mip_count = levels.len() as u32;
    let mut data = Vec::with_capacity(levels.iter().map(|l| l.len()).sum());
    for level in &levels {
        data.extend_from_slice(level);
    }
    let mut image = Image::new(
        bevy::render::render_resource::Extent3d {
            width: tex.0,
            height: tex.1,
            depth_or_array_layers: 1,
        },
        bevy::render::render_resource::TextureDimension::D2,
        levels[0].clone(),
        if srgb {
            bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb
        } else {
            bevy::render::render_resource::TextureFormat::Rgba8Unorm
        },
        bevy_asset::RenderAssetUsages::RENDER_WORLD | bevy_asset::RenderAssetUsages::MAIN_WORLD,
    );
    image.data = Some(data);
    image.texture_descriptor.mip_level_count = mip_count;
    image.sampler = bevy::image::ImageSampler::Descriptor(bevy::image::ImageSamplerDescriptor {
        address_mode_u: bevy::image::ImageAddressMode::Repeat,
        address_mode_v: bevy::image::ImageAddressMode::Repeat,
        address_mode_w: bevy::image::ImageAddressMode::Repeat,
        mag_filter: bevy::image::ImageFilterMode::Linear,
        min_filter: bevy::image::ImageFilterMode::Linear,
        mipmap_filter: bevy::image::ImageFilterMode::Linear,
        anisotropy_clamp: 8,
        ..Default::default()
    });
    images.add(image)
}


/// Rebuild an existing Image's mip chain from RGBA8 pixels
/// (mirrors `make_image`'s post-construction mutation).
pub(crate) fn fill_image_mips(image: &mut Image, width: u32, height: u32, rgba: &[u8]) {
    let levels = world_mesh::mip_chain(rgba, width, height);
    let mut data = Vec::with_capacity(levels.iter().map(|l| l.len()).sum());
    for level in &levels {
        data.extend_from_slice(level);
    }
    image.data = Some(data);
    image.texture_descriptor.mip_level_count = levels.len() as u32;
    image.texture_descriptor.size = bevy::render::render_resource::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
}

