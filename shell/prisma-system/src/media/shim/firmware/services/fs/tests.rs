use super::super::{Services, DEVICE, HANDLE_PROTOCOL};
use super::*;
use crate::media::shim::{fixture, load};
use prisma_runtime::executor::gpr::RAX;
const OUT: u64 = 0x30000;
const NAME: u64 = 0x31000;
const SIZE: u64 = 0x32000;
const DEST: u64 = 0x30_0ff8;

fn call(m: &mut Machine, fw: &mut Services, pc: u64, args: [u64; 4]) -> Result<u64> {
    m.rip = pc;
    for (r, val) in [RCX, RDX, R8, R9].into_iter().zip(args) {
        m.frame.gpr[r] = val;
    }
    fw.dispatch(m)?;
    Ok(m.frame.gpr[RAX])
}

fn op(m: &mut Machine, fw: &mut Services, index: u64, args: [u64; 4]) -> Result<u64> {
    let pc = m.ram.word(args[0] + 8 * index)?;
    call(m, fw, pc, args)
}

fn setup(media: &BootMedia) -> (Machine, Services<'_>, u64) {
    let mut m = load(media).unwrap();
    let mut fw = Services::new();
    fw.mount(&mut m, media).unwrap();
    m.ram.write(NAME, &GUID).unwrap();
    assert_eq!(
        call(&mut m, &mut fw, HANDLE_PROTOCOL, [DEVICE, NAME, OUT, 0]),
        Ok(0)
    );
    let fs = m.ram.word(OUT).unwrap();
    assert_eq!(fs, PROTOCOL);
    assert_eq!(op(&mut m, &mut fw, 1, [fs, OUT, 0, 0]), Ok(0));
    let root = m.ram.word(OUT).unwrap();
    (m, fw, root)
}

fn open(m: &mut Machine, fw: &mut Services, parent: u64, path: &str) -> u64 {
    let bytes = path
        .encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect::<Vec<_>>();
    m.ram.write(NAME, &bytes).unwrap();
    let status = op(m, fw, 1, [parent, OUT, NAME, 1]).unwrap();
    if status == 0 {
        m.ram.word(OUT).unwrap()
    } else {
        status
    }
}

#[test]
fn verified_lab_image_efi_file_reads_grub_to_eof_and_queries_info() {
    let Some(media) = fixture() else { return };
    let (mut m, mut fw, root) = setup(&media);
    let dir = open(&mut m, &mut fw, root, r"\EFI\boot");
    let file = open(&mut m, &mut fw, dir, r".\GrubX64.EFI");
    m.ram.write(NAME, &FILE_INFO).unwrap();
    assert_eq!(
        op(&mut m, &mut fw, 8, [file, NAME, SIZE, 0]),
        Ok(super::super::SMALL)
    );
    assert_eq!(m.ram.word(SIZE), Ok(104));
    assert_eq!(op(&mut m, &mut fw, 8, [file, NAME, SIZE, DEST]), Ok(0));
    assert_eq!(m.ram.word(DEST + 8), Ok(media.grubx64().len() as u64));
    m.ram.write(SIZE, &u64::MAX.to_le_bytes()).unwrap();
    assert_eq!(op(&mut m, &mut fw, 4, [file, SIZE, DEST, 0]), Ok(0));
    let len = m.ram.word(SIZE).unwrap() as usize;
    assert_eq!(m.ram.region(DEST, len).unwrap(), media.grubx64());
    assert_eq!(op(&mut m, &mut fw, 4, [file, SIZE, DEST, 0]), Ok(0));
    assert_eq!(m.ram.word(SIZE), Ok(0));
    assert_eq!(op(&mut m, &mut fw, 6, [file, OUT, 0, 0]), Ok(0));
    assert_eq!(m.ram.word(OUT), Ok(len as u64));
    assert_eq!(op(&mut m, &mut fw, 7, [file, 1, 0, 0]), Ok(0));
    m.ram.write(SIZE, &1u64.to_le_bytes()).unwrap();
    assert_eq!(op(&mut m, &mut fw, 4, [file, SIZE, DEST, 0]), Ok(0));
    assert_eq!(m.ram.read::<1>(DEST), Ok(*b"Z"));
    for h in [file, dir, root] {
        assert_eq!(op(&mut m, &mut fw, 2, [h, 0, 0, 0]), Ok(0));
        assert_eq!(op(&mut m, &mut fw, 2, [h, 0, 0, 0]), Ok(INVALID));
    }
    println!("EFI GRUB readback {len} bytes checked against the original image");
}

#[test]
fn verified_lab_image_efi_file_directory_listing_is_repeatable_and_read_only() {
    let Some(media) = fixture() else { return };
    let (mut m, mut fw, root) = setup(&media);
    let dir = open(&mut m, &mut fw, root, r"EFI\BOOT");
    assert_eq!(open(&mut m, &mut fw, dir, r"..\..\etc\passwd"), MISSING);
    assert_eq!(
        open(&mut m, &mut fw, dir, r"shim_certificate_0.efi"),
        MISSING
    );
    assert_eq!(
        op(&mut m, &mut fw, 1, [dir, OUT, NAME, 3]),
        Ok(WRITE_PROTECTED)
    );
    assert_eq!(
        op(&mut m, &mut fw, 4, [dir, SIZE, DEST, 0]),
        Ok(super::super::SMALL)
    );
    for name in ["bootx64.efi", "grubx64.efi", "mmx64.efi"] {
        m.ram.write(SIZE, &256u64.to_le_bytes()).unwrap();
        assert_eq!(op(&mut m, &mut fw, 4, [dir, SIZE, DEST, 0]), Ok(0));
        let bytes = name
            .encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>();
        assert_eq!(m.ram.region(DEST + 80, bytes.len()).unwrap(), bytes);
    }
    assert_eq!(op(&mut m, &mut fw, 4, [dir, SIZE, DEST, 0]), Ok(0));
    assert_eq!(m.ram.word(SIZE), Ok(0));
    assert_eq!(op(&mut m, &mut fw, 7, [dir, 0, 0, 0]), Ok(0));
    assert_eq!(
        op(&mut m, &mut fw, 4, [dir, SIZE, DEST, 0]),
        Ok(super::super::SMALL)
    );
    let cfg = open(&mut m, &mut fw, dir, r"\boot\grub\grub.cfg");
    assert_eq!(
        op(&mut m, &mut fw, 5, [cfg, SIZE, DEST, 0]),
        Ok(WRITE_PROTECTED)
    );
    assert_eq!(op(&mut m, &mut fw, 4, [cfg, SIZE, DEST, 0]), Ok(0));
    assert_eq!(m.ram.word(SIZE), Ok(104));
    let text = std::str::from_utf8(m.ram.region(DEST, 104).unwrap()).unwrap();
    assert!(text.contains("/.disk/info") && text.contains("configfile"));
}

#[test]
fn verified_lab_image_efi_file_checks_page_faults_before_advancing_and_caps_handles() {
    let Some(media) = fixture() else { return };
    let (mut m, mut fw, root) = setup(&media);
    let file = open(&mut m, &mut fw, root, r"EFI\boot\bootx64.efi");
    m.ram.write(SIZE, &8192u64.to_le_bytes()).unwrap();
    let dest = m.ram.len() as u64 - 4096;
    assert!(matches!(
        op(&mut m, &mut fw, 4, [file, SIZE, dest, 0]),
        Err(Error::PageFault(_))
    ));
    assert_eq!(m.ram.word(dest), Ok(0));
    assert_eq!(m.ram.word(SIZE), Ok(8192));
    assert_eq!(op(&mut m, &mut fw, 6, [file, OUT, 0, 0]), Ok(0));
    assert_eq!(m.ram.word(OUT), Ok(0));
    for _ in 2..MAX_OPEN {
        assert_eq!(op(&mut m, &mut fw, 1, [PROTOCOL, OUT, 0, 0]), Ok(0));
    }
    assert_eq!(op(&mut m, &mut fw, 1, [PROTOCOL, OUT, 0, 0]), Ok(EXHAUSTED));
    assert_eq!(op(&mut m, &mut fw, 3, [file, 0, 0, 0]), Ok(2));
    assert_eq!(op(&mut m, &mut fw, 1, [PROTOCOL, OUT, 0, 0]), Ok(0));
}
