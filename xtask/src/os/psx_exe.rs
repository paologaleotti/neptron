//! The PlayStation test program of `cargo xtask core-trace`: a PS-EXE that
//! this module writes, so no binary is in the repository and no disc image
//! of unclear licence is needed (`docs/spec/playstation.md`, section 8).
//!
//! The program sets a 320x240 NTSC display, draws four colour bars (red,
//! green, blue, white) with the fill command of the GPU, and loops. It
//! needs no BIOS call: each core starts a PS-EXE with its own fall-back
//! BIOS when it has no BIOS file.

/// The path of the program below the shared directory of the guest, as a
/// case names its content.
pub const PATH: &str = "psx/neptron-bars.exe";

/// Where the program loads and starts: the first address after the area of
/// the BIOS in main RAM, as the PlayStation SDKs link a program.
const LOAD_ADDRESS: u32 = 0x8001_0000;
/// The start of the stack, near the end of the 2 MiB of main RAM.
const STACK_ADDRESS: u32 = 0x801F_FF00;
/// The header of a PS-EXE.
const HEADER_BYTES: usize = 0x800;
/// The text section is a whole number of CD sectors.
const SECTOR_BYTES: usize = 0x800;
/// The region text of the header, which a BIOS reads.
const REGION_TEXT: &[u8] = b"Sony Computer Entertainment Inc. for North America area";
/// Where the region text starts in the header.
const REGION_OFFSET: usize = 0x4C;

/// The GPU ports, at their offsets from `0x1F80_0000`.
const GP0: i16 = 0x1810;
const GP1: i16 = 0x1814;

/// The registers that the program uses: `t0` holds the base of the I/O
/// ports, `t1` each value.
const T0: u32 = 8;
const T1: u32 = 9;

/// The GPU writes of the program, port and word, in order.
const GPU_WRITES: [(i16, u32); 22] = [
    // GP1(00h): reset the GPU.
    (GP1, 0x0000_0000),
    // GP1(08h): 320 pixels, 240 lines, NTSC, 15-bit colour, progressive.
    (GP1, 0x0800_0001),
    // GP1(06h): the horizontal range 608 to 3168, 2560 clocks of 8 dots.
    (GP1, 0x06C6_0260),
    // GP1(07h): the vertical range 16 to 256, 240 lines.
    (GP1, 0x0704_0010),
    // GP1(05h): the display starts at the top left of VRAM.
    (GP1, 0x0500_0000),
    // GP1(03h): the display on.
    (GP1, 0x0300_0000),
    // GP0(E1h): drawing to the displayed area is allowed.
    (GP0, 0xE100_0400),
    // GP0(E3h), (E4h), (E5h): the drawing area 0,0 to 319,239, no offset.
    (GP0, 0xE300_0000),
    (GP0, 0xE403_BD3F),
    (GP0, 0xE500_0000),
    // GP0(02h): four fills of 80x240, colour 0xBBGGRR.
    (GP0, 0x0200_00FF),
    (GP0, 0x0000_0000),
    (GP0, 0x00F0_0050),
    (GP0, 0x0200_FF00),
    (GP0, 0x0000_0050),
    (GP0, 0x00F0_0050),
    (GP0, 0x02FF_0000),
    (GP0, 0x0000_00A0),
    (GP0, 0x00F0_0050),
    (GP0, 0x02FF_FFFF),
    (GP0, 0x0000_00F0),
    (GP0, 0x00F0_0050),
];

/// The bytes of the program: the header and the text section.
pub fn program() -> Vec<u8> {
    let text = text_section();
    let mut exe = vec![0u8; HEADER_BYTES];
    exe[..8].copy_from_slice(b"PS-X EXE");
    put_word(&mut exe, 0x10, LOAD_ADDRESS);
    put_word(&mut exe, 0x18, LOAD_ADDRESS);
    put_word(
        &mut exe,
        0x1C,
        u32::try_from(text.len()).unwrap_or(u32::MAX),
    );
    put_word(&mut exe, 0x30, STACK_ADDRESS);
    exe[REGION_OFFSET..REGION_OFFSET + REGION_TEXT.len()].copy_from_slice(REGION_TEXT);
    exe.extend_from_slice(&text);
    exe
}

/// The MIPS code, padded to a whole sector.
fn text_section() -> Vec<u8> {
    let mut words = vec![lui(T0, 0x1F80)];
    for (port, value) in GPU_WRITES {
        words.push(lui(T1, (value >> 16) as u16));
        words.push(ori(T1, T1, value as u16));
        words.push(sw(T1, T0, port));
    }
    // A branch to itself, and the delay slot.
    words.push(0x1000_FFFF);
    words.push(0);
    let mut text: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    text.resize(text.len().div_ceil(SECTOR_BYTES) * SECTOR_BYTES, 0);
    text
}

fn put_word(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn lui(rt: u32, imm: u16) -> u32 {
    (0x0F << 26) | (rt << 16) | u32::from(imm)
}

fn ori(rt: u32, rs: u32, imm: u16) -> u32 {
    (0x0D << 26) | (rs << 21) | (rt << 16) | u32::from(imm)
}

fn sw(rt: u32, base: u32, offset: i16) -> u32 {
    (0x2B << 26) | (base << 21) | (rt << 16) | u32::from(offset as u16)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The traces of the PlayStation cores were recorded with these bytes.
    /// A change of the program changes the traces: record them again, read
    /// every changed line, and change this hash in the same commit.
    const PROGRAM_SHA256: &str = "38ee4c8d30ebd6dd71c22fada8373801cb931dcc65c0faad3470d6bcc64f230f";

    #[test]
    fn the_program_is_a_ps_exe_with_its_text_after_the_header() {
        let exe = program();
        assert_eq!(&exe[..8], b"PS-X EXE");
        assert_eq!(exe.len(), HEADER_BYTES + SECTOR_BYTES);
        let word = |at: usize| u32::from_le_bytes(exe[at..at + 4].try_into().unwrap());
        assert_eq!(word(0x10), LOAD_ADDRESS, "the start address");
        assert_eq!(word(0x18), LOAD_ADDRESS, "the load address");
        assert_eq!(word(0x1C) as usize, SECTOR_BYTES, "the text size");
        assert_eq!(word(0x30), STACK_ADDRESS);
        assert!(exe[REGION_OFFSET..].starts_with(REGION_TEXT));
        assert_eq!(word(HEADER_BYTES), 0x3C08_1F80, "lui t0, 0x1f80");
    }

    #[test]
    fn the_instructions_encode_as_the_mips_manual_gives_them() {
        assert_eq!(lui(T1, 0x0800), 0x3C09_0800);
        assert_eq!(ori(T1, T1, 0x0001), 0x3529_0001);
        assert_eq!(sw(T1, T0, GP1), 0xAD09_1814);
        assert_eq!(sw(T1, T0, GP0), 0xAD09_1810);
    }

    #[test]
    fn the_program_ends_in_a_loop() {
        let exe = program();
        let words: Vec<u32> = exe[HEADER_BYTES..]
            .chunks_exact(4)
            .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
            .collect();
        let end = words.iter().rposition(|&w| w != 0).unwrap();
        assert_eq!(words[end], 0x1000_FFFF, "beq zero, zero, -1");
        assert_eq!(words.len(), SECTOR_BYTES / 4);
        assert_eq!(1 + GPU_WRITES.len() * 3 + 2, end + 2);
    }

    #[test]
    fn the_program_is_the_one_of_the_traces() {
        assert_eq!(crate::sha256::hex(&program()), PROGRAM_SHA256);
    }
}
