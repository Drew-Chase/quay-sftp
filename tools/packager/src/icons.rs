use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use resvg::{tiny_skia, usvg};

use crate::files;
use crate::project::APP_ID;

pub const PNG_SIZES: [u32; 8] = [16, 32, 48, 64, 128, 256, 512, 1024];
const ICO_SIZES: [u32; 6] = [16, 32, 48, 64, 128, 256];
const ICNS_ENTRIES: [(&[u8; 4], u32); 10] = [
    (b"icp4", 16),
    (b"icp5", 32),
    (b"ic07", 128),
    (b"ic08", 256),
    (b"ic09", 512),
    (b"ic10", 1024),
    (b"ic11", 32),
    (b"ic12", 64),
    (b"ic13", 256),
    (b"ic14", 512),
];

pub struct Artwork {
    tree: usvg::Tree,
}

impl Artwork {
    pub fn parse(svg: &str) -> Result<Self> {
        let tree = usvg::Tree::from_str(svg, &usvg::Options::default()).context("the icon is not valid SVG")?;
        Ok(Self { tree })
    }

    pub fn png(&self, size: u32) -> Result<Vec<u8>> {
        let mut image = tiny_skia::Pixmap::new(size, size).context("the icon size is zero")?;
        let drawn = self.tree.size();
        let scale = tiny_skia::Transform::from_scale(size as f32 / drawn.width(), size as f32 / drawn.height());
        resvg::render(&self.tree, scale, &mut image.as_mut());
        image.encode_png().context("the icon could not be written as PNG")
    }

    pub fn ico(&self) -> Result<Vec<u8>> {
        let images = ICO_SIZES
            .iter()
            .map(|&size| Ok((size, self.png(size)?)))
            .collect::<Result<Vec<_>>>()?;
        let mut bytes = vec![0, 0, 1, 0];
        bytes.extend((images.len() as u16).to_le_bytes());
        let mut offset = 6 + 16 * images.len() as u32;
        for (size, image) in &images {
            let side = u8::try_from(*size).unwrap_or(0);
            bytes.extend([side, side, 0, 0]);
            bytes.extend(1u16.to_le_bytes());
            bytes.extend(32u16.to_le_bytes());
            bytes.extend((image.len() as u32).to_le_bytes());
            bytes.extend(offset.to_le_bytes());
            offset += image.len() as u32;
        }
        bytes.extend(images.into_iter().flat_map(|(_, image)| image));
        Ok(bytes)
    }

    pub fn icns(&self) -> Result<Vec<u8>> {
        let mut entries = Vec::new();
        for (kind, size) in ICNS_ENTRIES {
            let image = self.png(size)?;
            entries.extend(kind);
            entries.extend((image.len() as u32 + 8).to_be_bytes());
            entries.extend(image);
        }
        let mut bytes = b"icns".to_vec();
        bytes.extend((entries.len() as u32 + 8).to_be_bytes());
        bytes.extend(entries);
        Ok(bytes)
    }
}

fn load(source: &Path) -> Result<Artwork> {
    let svg = fs::read_to_string(source).with_context(|| format!("could not read {}", source.display()))?;
    Artwork::parse(&svg)
}

fn write(path: &Path, bytes: Vec<u8>) -> Result<()> {
    fs::write(path, bytes).with_context(|| format!("could not write {}", path.display()))
}

pub fn write_ico(source: &Path, ico: &Path) -> Result<()> {
    write(ico, load(source)?.ico()?)
}

pub fn write_icns(source: &Path, icns: &Path) -> Result<()> {
    write(icns, load(source)?.icns()?)
}

pub fn write_hicolor(source: &Path, share: &Path) -> Result<()> {
    let artwork = load(source)?;
    for size in PNG_SIZES.into_iter().filter(|&size| size <= 512) {
        let directory = share.join(format!("icons/hicolor/{size}x{size}/apps"));
        files::create_directory(&directory)?;
        write(&directory.join(format!("{APP_ID}.png")), artwork.png(size)?)?;
    }
    Ok(())
}

pub fn write_all(source: &Path, directory: &Path) -> Result<()> {
    let artwork = load(source)?;
    files::create_directory(directory)?;
    for size in PNG_SIZES {
        write(&directory.join(format!("{size}.png")), artwork.png(size)?)?;
    }
    write(&directory.join("quay-sftp.ico"), artwork.ico()?)?;
    write(&directory.join("quay-sftp.icns"), artwork.icns()?)
}

#[cfg(test)]
#[path = "../tests/icons.rs"]
mod tests;
