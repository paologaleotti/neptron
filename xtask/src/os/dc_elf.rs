//! The Dreamcast test program of `cargo xtask core-trace`: an SH4 ELF that
//! this module writes, so no binary is in the repository and no disc image
//! of unclear licence is needed (`docs/spec/dreamcast.md`, section 9).
//!
//! Flycast boots an ELF with its HLE BIOS at `0x8C01_0000`. That BIOS
//! sets no video register, so the program sets the frame buffer, clears
//! the blank bit of `VO_CONTROL`, and sets the 525-line interlaced timing.
//! Then it fills a 640x480 RGB565 frame buffer with one colour again and
//! again, so the core shows a new frame at each vertical blank. After
//! [`PHASE_FILLS`] fills it sets the 263-line progressive timing, and
//! after as many more the interlaced one again: the core reports its
//! frame rate at each change after its first frame, so the trace holds
//! the rate of both.

/// The path of the program below the shared directory of the guest, as a
/// case names its content.
pub const PATH: &str = "dreamcast/neptron-fill.elf";

/// Where the HLE BIOS of Flycast loads and starts an ELF
/// (`core/reios/reios.cpp`, `reios_setup_state(0x8C010000)`).
const LOAD_ADDRESS: u32 = 0x8C01_0000;
/// `EM_SH`, the machine of the Hitachi SH family.
const MACHINE_SH: u16 = 42;
/// `EF_SH4`.
const FLAGS_SH4: u32 = 9;
const ELF_HEADER_BYTES: usize = 52;
const PROGRAM_HEADER_BYTES: usize = 32;
const SECTION_HEADER_BYTES: usize = 40;

/// The video registers of the PowerVR, at `0xA05F_8000` and up. Two base
/// registers reach them, since a store reaches 60 bytes past its base.
const PVR_LOW_BASE: u32 = 0xA05F_8040;
const PVR_HIGH_BASE: u32 = 0xA05F_80D0;
/// The frame buffer in video RAM, on the 32-bit path.
const VRAM: u32 = 0xA500_0000;

const WIDTH: u32 = 640;
const LINES_PER_FIELD: u32 = 240;
/// Bytes per pixel of the RGB565 frame buffer.
const PIXEL_BYTES: u32 = 2;
/// The colour of the picture, blue in RGB565, twice in one 32-bit word.
const FILL: u32 = 0x001F_001F;

/// `FB_R_SIZE`: 640 pixels as 320 words less one, 240 lines of a field
/// less one, and a modulus of one line plus one, so field 2 starts one line
/// after field 1.
const FB_R_SIZE: u32 =
    (WIDTH * PIXEL_BYTES / 4 - 1) | ((LINES_PER_FIELD - 1) << 10) | ((WIDTH / 2 + 1) << 20);
/// `FB_R_SOF2`: the second field starts one line into the buffer.
const FB_R_SOF2: u32 = WIDTH * PIXEL_BYTES;
/// `SPG_LOAD` of a progressive picture: 263 lines (`vcount` 262) of 858
/// clocks (`hcount` 857), the value after a reset.
const SPG_LOAD_240: u32 = (262 << 16) | 857;
/// `SPG_CONTROL` of a progressive NTSC picture (bit 6).
const SPG_CONTROL_240: u32 = 1 << 6;
/// `SPG_LOAD`: 525 lines (`vcount` 524) of 858 clocks (`hcount` 857).
const SPG_LOAD: u32 = (524 << 16) | 857;
/// `SPG_CONTROL`: interlace (bit 4) and NTSC (bit 6).
const SPG_CONTROL: u32 = (1 << 4) | (1 << 6);
/// `FB_R_CTRL`: the frame buffer on (bit 0), RGB565 (depth 1 in bits 2
/// and 3), the 13.5 MHz clock of the TV outputs (`vclk_div` 0).
const FB_R_CTRL: u32 = 1 | (1 << 2);
/// `VO_CONTROL`: video on (no `blank_video`, bit 3) and no pixel double.
/// The value after a reset, `0x108`, blanks the picture.
const VO_CONTROL: u32 = 0;
/// 32-bit stores that fill the 640x480 buffer once.
const FILL_STORES: u32 = WIDTH * LINES_PER_FIELD * 2 * PIXEL_BYTES / 4;
/// Fills of the buffer before each change of the timing. A fill takes a
/// few milliseconds of the emulated machine, so a phase lasts some frames.
const PHASE_FILLS: u32 = 100;

/// The SH4 registers of the program.
const R0: u16 = 0;
const R1: u16 = 1;
const R2: u16 = 2;
const R3: u16 = 3;
const R4: u16 = 4;
const R5: u16 = 5;
const R6: u16 = 6;

/// One instruction, with a word of the literal pool when it loads one.
#[derive(Debug, Clone, Copy)]
enum Op {
    /// `mov.l @(disp,PC),Rn` of a pool word.
    Load(u16, u32),
    /// `mov.l Rm,@(disp,Rn)`: register, base, byte offset.
    StoreAt(u16, u16, u16),
    /// `mov.l Rm,@Rn`.
    Store(u16, u16),
    /// `add #imm,Rn`.
    Add(i8, u16),
    /// `dt Rn`.
    Dt(u16),
    /// `bf` to the instruction of this index.
    BranchIfFalse(usize),
    /// `bra` to the instruction of this index; a delay slot follows.
    Branch(usize),
    Nop,
}

/// The offsets of the video registers from their base register.
const AT_FB_R_CTRL: u16 = 0x44 - 0x40;
const AT_FB_R_SOF1: u16 = 0x50 - 0x40;
const AT_FB_R_SOF2: u16 = 0x54 - 0x40;
const AT_FB_R_SIZE: u16 = 0x5C - 0x40;
const AT_SPG_CONTROL: u16 = 0;
const AT_SPG_LOAD: u16 = 0xD8 - 0xD0;
const AT_VO_CONTROL: u16 = 0xE8 - 0xD0;

/// The program, one instruction per entry; a branch names the index of
/// its target.
fn ops() -> Vec<Op> {
    let mut ops = vec![
        Op::Load(R4, PVR_LOW_BASE),
        Op::Load(R5, PVR_HIGH_BASE),
        Op::Load(R0, FB_R_CTRL),
        Op::StoreAt(R0, R4, AT_FB_R_CTRL),
        Op::Load(R0, FB_R_SIZE),
        Op::StoreAt(R0, R4, AT_FB_R_SIZE),
        Op::Load(R0, 0),
        Op::StoreAt(R0, R4, AT_FB_R_SOF1),
        Op::Load(R0, FB_R_SOF2),
        Op::StoreAt(R0, R4, AT_FB_R_SOF2),
        Op::Load(R0, VO_CONTROL),
        Op::StoreAt(R0, R5, AT_VO_CONTROL),
    ];
    timing(&mut ops, SPG_LOAD, SPG_CONTROL);
    for (load, control) in [(SPG_LOAD_240, SPG_CONTROL_240), (SPG_LOAD, SPG_CONTROL)] {
        ops.push(Op::Load(R6, PHASE_FILLS));
        let fill_start = fill(&mut ops);
        ops.push(Op::Dt(R6));
        ops.push(Op::BranchIfFalse(fill_start));
        timing(&mut ops, load, control);
    }
    let fill_start = fill(&mut ops);
    ops.push(Op::Branch(fill_start));
    ops.push(Op::Nop);
    // A whole number of words of code keeps the pool aligned.
    if ops.len() % 2 == 1 {
        ops.push(Op::Nop);
    }
    ops
}

/// The writes of one timing. The core works out its frame rate at each
/// write of `SPG_LOAD` and `SPG_CONTROL`, with the clock of `FB_R_CTRL`,
/// so `FB_R_CTRL` is set before the first timing.
fn timing(ops: &mut Vec<Op>, load: u32, control: u32) {
    ops.extend([
        Op::Load(R0, load),
        Op::StoreAt(R0, R5, AT_SPG_LOAD),
        Op::Load(R0, control),
        Op::StoreAt(R0, R5, AT_SPG_CONTROL),
    ]);
}

/// One fill of the frame buffer. Returns the index of its first
/// instruction.
fn fill(ops: &mut Vec<Op>) -> usize {
    let start = ops.len();
    ops.extend([
        Op::Load(R1, VRAM),
        Op::Load(R2, FILL_STORES),
        Op::Load(R3, FILL),
    ]);
    let store = ops.len();
    ops.extend([
        Op::Store(R3, R1),
        Op::Add(4, R1),
        Op::Dt(R2),
        Op::BranchIfFalse(store),
    ]);
    start
}

/// The bytes of the ELF file.
pub fn program() -> Vec<u8> {
    let code = code();
    let code_at = ELF_HEADER_BYTES + PROGRAM_HEADER_BYTES;
    let sections_at = (code_at + code.len()).next_multiple_of(4);
    let mut elf = Vec::with_capacity(sections_at + SECTION_HEADER_BYTES);
    elf.extend_from_slice(b"\x7fELF");
    // 32-bit, little-endian, version 1, System V, padding.
    elf.extend_from_slice(&[1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    half(&mut elf, 2); // e_type: an executable
    half(&mut elf, MACHINE_SH);
    word(&mut elf, 1); // e_version
    word(&mut elf, LOAD_ADDRESS); // e_entry
    word(&mut elf, len32(ELF_HEADER_BYTES)); // e_phoff
    word(&mut elf, len32(sections_at)); // e_shoff
    word(&mut elf, FLAGS_SH4);
    half(&mut elf, len16(ELF_HEADER_BYTES));
    half(&mut elf, len16(PROGRAM_HEADER_BYTES));
    half(&mut elf, 1); // e_phnum
    half(&mut elf, len16(SECTION_HEADER_BYTES));
    // One null section: the loader of the core wants e_shstrndx below
    // e_shnum.
    half(&mut elf, 1); // e_shnum
    half(&mut elf, 0); // e_shstrndx
    word(&mut elf, 1); // p_type: PT_LOAD
    word(&mut elf, len32(code_at)); // p_offset
    word(&mut elf, LOAD_ADDRESS); // p_vaddr
    word(&mut elf, LOAD_ADDRESS); // p_paddr
    word(&mut elf, len32(code.len())); // p_filesz
    word(&mut elf, len32(code.len())); // p_memsz
    word(&mut elf, 5); // p_flags: read and execute
    word(&mut elf, 4); // p_align
    elf.extend_from_slice(&code);
    elf.resize(sections_at + SECTION_HEADER_BYTES, 0);
    elf
}

/// The code and its literal pool, which starts after the last instruction.
fn code() -> Vec<u8> {
    let program = ops();
    let pool_at = program.len() * 2;
    let mut pool: Vec<u32> = Vec::new();
    let mut code = Vec::with_capacity(pool_at + program.len() * 4);
    for (index, op) in program.iter().enumerate() {
        let at = index * 2;
        let instruction = match *op {
            Op::Load(rn, value) => {
                let slot = pool.iter().position(|&v| v == value).unwrap_or_else(|| {
                    pool.push(value);
                    pool.len() - 1
                });
                // The address is (PC & !3) + 4 + disp * 4.
                let disp = (pool_at + slot * 4 - ((at & !3) + 4)) / 4;
                0xD000 | (rn << 8) | disp_u8(disp)
            }
            Op::StoreAt(rm, rn, offset) => 0x1000 | (rn << 8) | (rm << 4) | (offset / 4),
            Op::Store(rm, rn) => 0x2002 | (rn << 8) | (rm << 4),
            Op::Add(imm, rn) => 0x7000 | (rn << 8) | u16::from(imm.to_le_bytes()[0]),
            Op::Dt(rn) => 0x4010 | (rn << 8),
            Op::BranchIfFalse(target) => 0x8B00 | (branch_disp(at, target) & 0xFF),
            Op::Branch(target) => 0xA000 | (branch_disp(at, target) & 0x0FFF),
            Op::Nop => 0x0009,
        };
        code.extend_from_slice(&instruction.to_le_bytes());
    }
    for value in pool {
        code.extend_from_slice(&value.to_le_bytes());
    }
    code
}

/// The displacement of a branch at byte `at` to instruction `target`, in
/// instructions from `at + 4`, as two's complement bits.
fn branch_disp(at: usize, target: usize) -> u16 {
    let from = i64::try_from(at).unwrap_or(0) + 4;
    let to = i64::try_from(target * 2).unwrap_or(0);
    ((to - from) / 2).to_le_bytes()[..2]
        .try_into()
        .map(u16::from_le_bytes)
        .unwrap_or(0)
}

fn disp_u8(disp: usize) -> u16 {
    u16::from(u8::try_from(disp).unwrap_or(u8::MAX))
}

fn len32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn len16(n: usize) -> u16 {
    u16::try_from(n).unwrap_or(u16::MAX)
}

fn half(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn word(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The trace of the Flycast GL case was recorded with these bytes. A
    /// change of the program changes the trace: record it again, read
    /// every changed line, and change this hash in the same commit.
    const PROGRAM_SHA256: &str = "fab48953f21b498fa65928f11f6ae71bc52391b03a1b3f845c996e193ff0ddb3";

    fn half_at(bytes: &[u8], at: usize) -> u16 {
        u16::from_le_bytes([bytes[at], bytes[at + 1]])
    }

    fn word_at(bytes: &[u8], at: usize) -> u32 {
        u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
    }

    #[test]
    fn the_file_is_an_sh4_elf_that_loads_at_the_start_of_the_hle_bios() {
        let elf = program();
        assert_eq!(&elf[..4], b"\x7fELF");
        assert_eq!(elf[4], 1, "32-bit");
        assert_eq!(elf[5], 1, "little-endian");
        assert_eq!(half_at(&elf, 18), MACHINE_SH);
        assert_eq!(word_at(&elf, 24), LOAD_ADDRESS, "the entry");
        assert_eq!(half_at(&elf, 42), 32, "e_phentsize");
        assert_eq!(half_at(&elf, 46), 40, "e_shentsize");
        assert!(
            half_at(&elf, 50) < half_at(&elf, 48),
            "e_shstrndx < e_shnum"
        );
        let ph = ELF_HEADER_BYTES;
        assert_eq!(word_at(&elf, ph), 1, "PT_LOAD");
        assert_eq!(word_at(&elf, ph + 8), LOAD_ADDRESS);
        let (offset, size) = (word_at(&elf, ph + 4) as usize, word_at(&elf, ph + 16));
        assert_eq!(&elf[offset..offset + size as usize], code().as_slice());
        let sh = word_at(&elf, 32) as usize;
        assert_eq!(elf.len(), sh + SECTION_HEADER_BYTES);
        assert!(elf[sh..].iter().all(|&b| b == 0), "the null section");
    }

    fn encoded(op: Op) -> u16 {
        let program = ops();
        let index = program
            .iter()
            .position(|o| format!("{o:?}") == format!("{op:?}"))
            .unwrap();
        half_at(&code(), index * 2)
    }

    #[test]
    fn the_instructions_encode_as_the_sh4_manual_gives_them() {
        assert_eq!(encoded(Op::StoreAt(R0, R4, AT_FB_R_CTRL)), 0x1401);
        assert_eq!(encoded(Op::StoreAt(R0, R4, AT_FB_R_SIZE)), 0x1407);
        assert_eq!(encoded(Op::StoreAt(R0, R4, AT_FB_R_SOF1)), 0x1404);
        assert_eq!(encoded(Op::StoreAt(R0, R4, AT_FB_R_SOF2)), 0x1405);
        assert_eq!(encoded(Op::StoreAt(R0, R5, AT_SPG_LOAD)), 0x1502);
        assert_eq!(encoded(Op::StoreAt(R0, R5, AT_SPG_CONTROL)), 0x1500);
        assert_eq!(encoded(Op::StoreAt(R0, R5, AT_VO_CONTROL)), 0x1506);
        assert_eq!(encoded(Op::Store(R3, R1)), 0x2132, "mov.l r3,@r1");
        assert_eq!(encoded(Op::Add(4, R1)), 0x7104, "add #4,r1");
        assert_eq!(encoded(Op::Dt(R2)), 0x4210, "dt r2");
        assert_eq!(encoded(Op::Dt(R6)), 0x4610, "dt r6");
        assert_eq!(encoded(Op::Nop), 0x0009);
        assert_eq!(half_at(&code(), 0) & 0xFF00, 0xD400, "mov.l @(disp,pc),r4");
    }

    #[test]
    fn every_branch_lands_on_its_target() {
        let program = ops();
        let code = code();
        let mut branches = 0;
        for (index, op) in program.iter().enumerate() {
            let word = half_at(&code, index * 2);
            let (target, disp) = match *op {
                Op::BranchIfFalse(t) => (t, i64::from(word as u8 as i8)),
                Op::Branch(t) => {
                    let d = i64::from(word & 0x0FFF);
                    (t, if d >= 0x800 { d - 0x1000 } else { d })
                }
                _ => continue,
            };
            branches += 1;
            let at = i64::try_from(index * 2).unwrap();
            assert_eq!(
                at + 4 + disp * 2,
                i64::try_from(target * 2).unwrap(),
                "{index}"
            );
            assert!(target < index, "every branch goes back: {index}");
        }
        assert_eq!(
            branches,
            3 + 2 + 1,
            "the store loop of each fill, two phases, the end"
        );
        assert!(matches!(
            program[program.len() - 2..],
            [Op::Branch(_), Op::Nop] | [Op::Nop, Op::Nop]
        ));
        assert_eq!(program.len() % 2, 0);
    }

    #[test]
    fn the_timings_go_interlaced_progressive_interlaced() {
        let loads: Vec<u32> = ops()
            .iter()
            .filter_map(|op| match op {
                Op::Load(R0, v) if [SPG_LOAD, SPG_LOAD_240].contains(v) => Some(*v),
                _ => None,
            })
            .collect();
        assert_eq!(loads, [SPG_LOAD, SPG_LOAD_240, SPG_LOAD]);
    }

    #[test]
    fn the_registers_set_a_640x480_interlaced_ntsc_picture() {
        assert_eq!(FB_R_SIZE & 0x3FF, 319, "320 words of a line, less one");
        assert_eq!((FB_R_SIZE >> 10) & 0x3FF, 239);
        assert_eq!((FB_R_SIZE >> 20) & 0x3FF, 321);
        assert_eq!(FB_R_SOF2, 1_280);
        assert_eq!(SPG_LOAD, 0x020C_0359);
        assert_eq!(SPG_LOAD_240, 0x0106_0359, "the value after a reset");
        assert_eq!(SPG_CONTROL_240, 0x40);
        assert_eq!(SPG_CONTROL, 0x50);
        assert_eq!(FB_R_CTRL, 0x5);
        assert_eq!(FILL_STORES, 153_600);
        assert_eq!(VO_CONTROL & (1 << 3), 0, "no blank_video");
    }

    #[test]
    fn the_program_is_the_one_of_the_trace() {
        assert_eq!(crate::sha256::hex(&program()), PROGRAM_SHA256);
    }
}
