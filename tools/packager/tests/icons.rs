use super::*;

const SOURCE: &str = include_str!("../../../.design/assets/logo/app-icon.svg");

fn artwork() -> Artwork {
    Artwork::parse(SOURCE).unwrap()
}

fn decode(data: &[u8]) -> (u32, Vec<u8>) {
    let mut reader = png::Decoder::new(std::io::Cursor::new(data)).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!(info.width, info.height);
    (info.width, pixels)
}

#[test]
fn the_icon_is_drawn_with_transparent_corners() {
    for wanted in PNG_SIZES {
        let (side, pixels) = decode(&artwork().png(wanted).unwrap());
        assert_eq!(side, wanted);
        assert_eq!(pixels[3], 0);
        assert!(pixels.chunks(4).any(|pixel| pixel[3] == 255));
    }
}

#[test]
fn the_ico_lists_every_image_at_its_offset() {
    let ico = artwork().ico().unwrap();
    assert_eq!(u16::from_le_bytes([ico[4], ico[5]]) as usize, ICO_SIZES.len());
    for (index, size) in ICO_SIZES.iter().enumerate() {
        let entry = &ico[6 + 16 * index..][..16];
        let length = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
        let offset = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
        assert_eq!(decode(&ico[offset..offset + length]).0, *size);
    }
}

#[test]
fn the_icns_declares_its_own_length_and_entries() {
    let icns = artwork().icns().unwrap();
    assert_eq!(&icns[..4], b"icns");
    assert_eq!(u32::from_be_bytes(icns[4..8].try_into().unwrap()) as usize, icns.len());
    let mut offset = 8;
    for (kind, size) in ICNS_ENTRIES {
        assert_eq!(&icns[offset..offset + 4], kind);
        let length = u32::from_be_bytes(icns[offset + 4..offset + 8].try_into().unwrap()) as usize;
        assert_eq!(decode(&icns[offset + 8..offset + length]).0, size);
        offset += length;
    }
    assert_eq!(offset, icns.len());
}

#[test]
fn refuses_artwork_that_is_not_svg() {
    assert!(Artwork::parse("not a drawing").is_err());
}
