use super::*;

/// `DRM_FORMAT_ARGB8888`, `AR24`.
const ARGB8888: u32 = 0x3432_5241;
/// `DRM_FORMAT_RGB565`, `RG16`.
const RGB565: u32 = 0x3631_4752;
/// `DRM_FORMAT_NV12`, `NV12`.
const NV12: u32 = 0x3231_564e;

/// `I915_FORMAT_MOD_X_TILED` to `I915_FORMAT_MOD_Yf_TILED_CCS`.
const I915_X: u64 = 0x0100_0000_0000_0001;
const I915_Y: u64 = 0x0100_0000_0000_0002;
const I915_YF: u64 = 0x0100_0000_0000_0003;
const I915_Y_CCS: u64 = 0x0100_0000_0000_0004;
const I915_YF_CCS: u64 = 0x0100_0000_0000_0005;
/// `DRM_FORMAT_MOD_BROADCOM_VC4_T_TILED` and the SAND layouts.
const VC4_T_TILED: u64 = 0x0700_0000_0000_0001;
const VC4_SAND64: u64 = 0x0700_0000_0000_0002;
const VC4_SAND128: u64 = 0x0700_0000_0000_0003;
const VC4_SAND256: u64 = 0x0700_0000_0000_0004;
/// AMD layouts of `AMD_FMT_MOD`: a tiled layout, and two with DCC.
const AMD_TILED: u64 = 0x0200_0000_0000_1901;
const AMD_DCC: u64 = 0x0200_0000_0004_1901;
const AMD_DCC_RETILE: u64 = 0x0200_0000_000c_1901;
/// The six block-linear layouts of `DRM_FORMAT_MOD_NVIDIA_BLOCK_LINEAR_2D`
/// that nouveau offers, one for each block height of 1 to 32 GOBs.
const NV_BLOCK_0: u64 = 0x0300_0000_0060_6010;
const NV_BLOCK_1: u64 = 0x0300_0000_0060_6011;
const NV_BLOCK_2: u64 = 0x0300_0000_0060_6012;
const NV_BLOCK_3: u64 = 0x0300_0000_0060_6013;
const NV_BLOCK_4: u64 = 0x0300_0000_0060_6014;
const NV_BLOCK_5: u64 = 0x0300_0000_0060_6015;
/// The block-linear layouts of nouveau, from the smallest block height.
const NV_BLOCKS: [u64; 6] = [
    NV_BLOCK_0, NV_BLOCK_1, NV_BLOCK_2, NV_BLOCK_3, NV_BLOCK_4, NV_BLOCK_5,
];

/// One `struct drm_format_modifier`: a mask of the formats from `start`,
/// and the modifier.
struct Entry {
    mask: u64,
    start: u32,
    modifier: u64,
}

/// An `IN_FORMATS` blob as the kernel writes it: the header, the formats,
/// then the modifiers at an offset aligned to 8 bytes.
fn blob(formats: &[u32], entries: &[Entry]) -> Vec<u8> {
    let formats_offset = 24_u32;
    let formats_end = formats_offset + 4 * formats.len() as u32;
    let modifiers_offset = formats_end.next_multiple_of(8);
    let header = [
        1,
        0,
        formats.len() as u32,
        formats_offset,
        entries.len() as u32,
        modifiers_offset,
    ];
    let mut out: Vec<u8> = header.iter().flat_map(|v| v.to_ne_bytes()).collect();
    out.extend(formats.iter().flat_map(|f| f.to_ne_bytes()));
    out.resize(modifiers_offset as usize, 0);
    for e in entries {
        out.extend(e.mask.to_ne_bytes());
        out.extend(e.start.to_ne_bytes());
        out.extend(0_u32.to_ne_bytes());
        out.extend(e.modifier.to_ne_bytes());
    }
    out
}

/// A modifier entry for the formats at the indexes `on`.
fn entry(modifier: u64, on: &[u32]) -> Entry {
    Entry {
        mask: on.iter().fold(0, |m, &i| m | (1 << i)),
        start: 0,
        modifier,
    }
}

/// The primary plane of `i915` gen9: XRGB8888 at index 1, with every
/// layout of `skl_plane_caps`.
fn i915_gen9() -> Vec<u8> {
    blob(
        &[RGB565, FORMAT_XRGB8888, ARGB8888, NV12],
        &[
            entry(I915_X, &[0, 1, 2, 3]),
            entry(I915_Y, &[0, 1, 2, 3]),
            entry(I915_YF, &[0, 1, 2, 3]),
            entry(I915_Y_CCS, &[1, 2]),
            entry(I915_YF_CCS, &[1, 2]),
            entry(MOD_LINEAR, &[0, 1, 2, 3]),
        ],
    )
}

/// The plane counts of GBM with iris on i915 gen9: two planes for a CCS
/// layout, and no count for Yf, which iris does not render into. The list
/// that a machine accepts depends on its Mesa.
fn i915_planes(modifier: u64) -> i32 {
    match modifier {
        I915_Y_CCS => 2,
        I915_YF | I915_YF_CCS => -1,
        _ => 1,
    }
}

/// The primary plane of `vc4`: T-tiled for the RGB formats, SAND for NV12
/// only.
fn vc4() -> Vec<u8> {
    blob(
        &[FORMAT_XRGB8888, ARGB8888, RGB565, NV12],
        &[
            entry(VC4_T_TILED, &[0, 1, 2]),
            entry(VC4_SAND64, &[3]),
            entry(VC4_SAND128, &[3]),
            entry(VC4_SAND256, &[3]),
            entry(MOD_LINEAR, &[0, 1, 2, 3]),
        ],
    )
}

/// A plane of `amdgpu`: a tiled layout, DCC with metadata in plane 1, and
/// DCC with a third plane for the retile.
fn amdgpu() -> Vec<u8> {
    blob(
        &[ARGB8888, FORMAT_XRGB8888],
        &[
            entry(AMD_TILED, &[0, 1]),
            entry(AMD_DCC, &[0, 1]),
            entry(AMD_DCC_RETILE, &[0, 1]),
            entry(MOD_LINEAR, &[0, 1]),
            entry(MOD_INVALID, &[0, 1]),
        ],
    )
}

fn amdgpu_planes(modifier: u64) -> i32 {
    match modifier {
        AMD_DCC => 2,
        AMD_DCC_RETILE => 3,
        _ => 1,
    }
}

/// The primary plane of `nouveau` `dispnv50`: block-linear layouts and
/// LINEAR, one plane each.
fn nouveau() -> Vec<u8> {
    blob(
        &[FORMAT_XRGB8888],
        &[
            entry(NV_BLOCK_0, &[0]),
            entry(NV_BLOCK_1, &[0]),
            entry(NV_BLOCK_2, &[0]),
            entry(NV_BLOCK_3, &[0]),
            entry(NV_BLOCK_4, &[0]),
            entry(NV_BLOCK_5, &[0]),
            entry(MOD_LINEAR, &[0]),
        ],
    )
}

/// The primary plane of `vkms`: LINEAR only.
fn vkms() -> Vec<u8> {
    blob(&[FORMAT_XRGB8888, ARGB8888], &[entry(MOD_LINEAR, &[0, 1])])
}

fn offer(blob: &[u8]) -> Vec<u64> {
    offered_modifiers(blob, FORMAT_XRGB8888).expect("a blob of the kernel")
}

#[test]
fn i915_gen9_offers_every_layout_and_accepts_the_ones_with_one_plane() {
    let offered = offer(&i915_gen9());
    assert_eq!(
        offered,
        [I915_X, I915_Y, I915_YF, I915_Y_CCS, I915_YF_CCS, MOD_LINEAR]
    );
    assert_eq!(
        accepted_modifiers(&offered, i915_planes, ScanoutLayout::Auto),
        [I915_X, I915_Y, MOD_LINEAR]
    );
}

#[test]
fn vc4_offers_t_tiled_and_linear_for_xrgb8888_and_sand_only_for_nv12() {
    let offered = offer(&vc4());
    assert_eq!(offered, [VC4_T_TILED, MOD_LINEAR]);
    assert_eq!(
        offered_modifiers(&vc4(), NV12).unwrap(),
        [VC4_SAND64, VC4_SAND128, VC4_SAND256, MOD_LINEAR]
    );
    assert_eq!(
        accepted_modifiers(&offered, |_| 1, ScanoutLayout::Auto),
        [VC4_T_TILED, MOD_LINEAR]
    );
}

#[test]
fn amdgpu_loses_its_dcc_layouts_and_the_implicit_one() {
    let offered = offer(&amdgpu());
    assert_eq!(
        offered,
        [AMD_TILED, AMD_DCC, AMD_DCC_RETILE, MOD_LINEAR, MOD_INVALID]
    );
    assert_eq!(
        accepted_modifiers(&offered, amdgpu_planes, ScanoutLayout::Auto),
        [AMD_TILED, MOD_LINEAR]
    );
}

#[test]
fn nouveau_keeps_every_block_linear_layout() {
    let offered = offer(&nouveau());
    let mut expected = NV_BLOCKS.to_vec();
    expected.push(MOD_LINEAR);
    assert_eq!(offered, expected);
    assert_eq!(
        accepted_modifiers(&offered, |_| 1, ScanoutLayout::Auto),
        offered
    );
}

#[test]
fn vkms_offers_linear_only() {
    let offered = offer(&vkms());
    assert_eq!(offered, [MOD_LINEAR]);
    assert_eq!(
        accepted_modifiers(&offered, |_| 1, ScanoutLayout::Auto),
        [MOD_LINEAR]
    );
}

#[test]
fn a_format_the_plane_does_not_list_has_no_offer() {
    assert_eq!(offered_modifiers(&nouveau(), ARGB8888), Ok(Vec::new()));
}

#[test]
fn a_mask_past_64_formats_reads_from_its_start_index() {
    let mut formats = vec![RGB565; 70];
    formats[66] = FORMAT_XRGB8888;
    let blob = blob(
        &formats,
        &[
            Entry {
                mask: 1 << 2,
                start: 64,
                modifier: I915_X,
            },
            Entry {
                mask: 1 << 2,
                start: 0,
                modifier: I915_Y,
            },
        ],
    );
    assert_eq!(offer(&blob), [I915_X]);
}

#[test]
fn a_modifier_listed_twice_is_offered_once() {
    let blob = blob(
        &[FORMAT_XRGB8888],
        &[entry(MOD_LINEAR, &[0]), entry(MOD_LINEAR, &[0])],
    );
    assert_eq!(offer(&blob), [MOD_LINEAR]);
}

#[test]
fn a_blob_shorter_than_its_header_is_refused() {
    let whole = vkms();
    for len in [0, 4, 23] {
        assert_eq!(
            offered_modifiers(&whole[..len], FORMAT_XRGB8888),
            Err(InFormatsError::Short { len, header: 24 }),
            "{len}"
        );
    }
}

#[test]
fn a_blob_of_another_version_is_refused() {
    let mut blob = vkms();
    blob[..4].copy_from_slice(&2_u32.to_ne_bytes());
    assert_eq!(
        offered_modifiers(&blob, FORMAT_XRGB8888),
        Err(InFormatsError::Version {
            version: 2,
            known: 1
        })
    );
}

#[test]
fn a_cut_blob_is_refused() {
    let whole = vkms();
    let len = whole.len() - 1;
    assert_eq!(
        offered_modifiers(&whole[..len], FORMAT_XRGB8888),
        Err(InFormatsError::PastEnd {
            list: "modifiers",
            len
        })
    );
}

#[test]
fn offsets_and_counts_past_the_end_are_refused() {
    let set = |at: usize, value: u32| {
        let mut blob = vkms();
        blob[at..at + 4].copy_from_slice(&value.to_ne_bytes());
        blob
    };
    let len = vkms().len();
    for (blob, list) in [
        (set(8, 1000), "formats"),
        (set(12, u32::MAX), "formats"),
        (set(12, len as u32 - 4), "formats"),
        (set(16, 2), "modifiers"),
        (set(20, u32::MAX), "modifiers"),
        (set(16, u32::MAX), "modifiers"),
    ] {
        assert_eq!(
            offered_modifiers(&blob, FORMAT_XRGB8888),
            Err(InFormatsError::PastEnd { list, len }),
            "{list}"
        );
    }
}

#[test]
fn a_format_index_past_the_list_is_refused() {
    let past = blob(
        &[FORMAT_XRGB8888, ARGB8888],
        &[entry(MOD_LINEAR, &[0]), entry(I915_X, &[0, 2])],
    );
    assert_eq!(
        offered_modifiers(&past, FORMAT_XRGB8888),
        Err(InFormatsError::FormatPastList {
            modifier: I915_X,
            index: 2,
            count: 2
        })
    );
    let high = blob(
        &[FORMAT_XRGB8888],
        &[Entry {
            mask: 1,
            start: u32::MAX,
            modifier: I915_Y,
        }],
    );
    assert_eq!(
        offered_modifiers(&high, FORMAT_XRGB8888),
        Err(InFormatsError::FormatPastList {
            modifier: I915_Y,
            index: u64::from(u32::MAX),
            count: 1
        })
    );
}

#[test]
fn a_layout_with_an_aux_plane_or_an_unknown_count_is_denied() {
    let offered = [I915_Y, I915_Y_CCS, AMD_DCC, AMD_DCC_RETILE, VC4_T_TILED];
    let planes = |m| match m {
        I915_Y => 1,
        I915_Y_CCS | AMD_DCC => 2,
        AMD_DCC_RETILE => 3,
        _ => -1,
    };
    assert_eq!(
        accepted_modifiers(&offered, planes, ScanoutLayout::Auto),
        [I915_Y]
    );
}

#[test]
fn the_implicit_layout_is_never_accepted_from_a_blob() {
    assert_eq!(
        accepted_modifiers(&[MOD_INVALID, MOD_LINEAR], |_| 1, ScanoutLayout::Auto),
        [MOD_LINEAR]
    );
}

#[test]
fn linear_is_accepted_whatever_gbm_counts_for_it() {
    assert_eq!(
        accepted_modifiers(&[I915_X, MOD_LINEAR], |_| -1, ScanoutLayout::Auto),
        [MOD_LINEAR]
    );
}

#[test]
fn a_linear_layout_takes_linear_only_and_only_when_offered() {
    let offered = offer(&i915_gen9());
    assert_eq!(
        accepted_modifiers(&offered, i915_planes, ScanoutLayout::Linear),
        [MOD_LINEAR]
    );
    assert_eq!(
        accepted_modifiers(&[I915_X, I915_Y], |_| 1, ScanoutLayout::Linear),
        Vec::<u64>::new()
    );
}

#[test]
fn no_offer_gives_the_usage_flag() {
    for layout in [ScanoutLayout::Auto, ScanoutLayout::Linear] {
        assert_eq!(accepted_modifiers(&[], |_| 1, layout), Vec::<u64>::new());
    }
}

#[test]
fn the_linear_list_needs_linear_in_the_list() {
    assert_eq!(linear_modifiers(&[I915_Y, MOD_LINEAR]), [MOD_LINEAR]);
    assert_eq!(linear_modifiers(&[I915_Y]), Vec::<u64>::new());
    assert_eq!(linear_modifiers(&[]), Vec::<u64>::new());
}

#[test]
fn a_layout_has_a_name_on_the_command_line() {
    assert_eq!(ScanoutLayout::named("auto"), Some(ScanoutLayout::Auto));
    assert_eq!(ScanoutLayout::named("linear"), Some(ScanoutLayout::Linear));
    for name in ["", "Linear", "x-tiled", "tiled"] {
        assert_eq!(ScanoutLayout::named(name), None, "{name}");
    }
}

#[test]
fn each_modifier_has_a_generic_name() {
    assert_eq!(modifier_name(MOD_LINEAR), "linear");
    assert_eq!(modifier_name(MOD_INVALID), "linear by the usage flag");
    assert_eq!(modifier_name(I915_X), "intel:0x1");
    assert_eq!(modifier_name(VC4_T_TILED), "broadcom:0x1");
    assert_eq!(modifier_name(AMD_DCC), "amd:0x41901");
    assert_eq!(modifier_name(NV_BLOCK_4), "nvidia:0x606014");
    assert_eq!(modifier_name(0x0c00_0000_0000_0002), "apple:0x2");
    assert_eq!(modifier_name(0x4200_0000_0000_0007), "vendor 0x42:0x7");
}

#[test]
fn the_line_names_the_layout_and_the_list() {
    assert_eq!(
        scanout_line(&[I915_X, I915_Y, MOD_LINEAR], Some(I915_Y)),
        "scanout buffers intel:0x2 (0x100000000000002), asked for [intel:0x1, intel:0x2, linear]"
    );
    assert_eq!(
        scanout_line(&[], Some(MOD_INVALID)),
        "scanout buffers linear by the usage flag (0xffffffffffffff), asked for \
         [linear by the usage flag]"
    );
    assert_eq!(
        scanout_line(&[MOD_LINEAR], None),
        "scanout buffers with no framebuffer yet, asked for [linear]"
    );
}

#[test]
fn a_linear_buffer_goes_with_no_modifier() {
    assert_eq!(
        framebuffer_layout(MOD_LINEAR, &[I915_Y, MOD_LINEAR]),
        Some(FramebufferLayout::Linear)
    );
    assert_eq!(
        framebuffer_layout(MOD_LINEAR, &[]),
        Some(FramebufferLayout::Linear)
    );
}

#[test]
fn an_implicit_layout_is_linear_only_from_the_usage_flag() {
    assert_eq!(
        framebuffer_layout(MOD_INVALID, &[]),
        Some(FramebufferLayout::Linear)
    );
    assert_eq!(framebuffer_layout(MOD_INVALID, &[MOD_LINEAR]), None);
}

#[test]
fn an_adopted_layout_goes_with_its_modifier() {
    let adopted = [VC4_T_TILED, NV_BLOCK_0, AMD_TILED, I915_Y, MOD_LINEAR];
    for modifier in [VC4_T_TILED, NV_BLOCK_0, AMD_TILED, I915_Y] {
        assert_eq!(
            framebuffer_layout(modifier, &adopted),
            Some(FramebufferLayout::Modifier(modifier))
        );
    }
}

#[test]
fn a_layout_the_surface_did_not_ask_for_is_refused() {
    assert_eq!(framebuffer_layout(I915_Y_CCS, &[I915_Y, MOD_LINEAR]), None);
    assert_eq!(framebuffer_layout(I915_X, &[MOD_LINEAR]), None);
    assert_eq!(framebuffer_layout(I915_X, &[]), None);
}

/// The list that i915 gen9 accepts with iris: X, Y and LINEAR.
fn i915_accepted() -> Vec<u64> {
    accepted_modifiers(&offer(&i915_gen9()), i915_planes, ScanoutLayout::Auto)
}

/// The list that i915 gen9 accepts with a Mesa that gives Yf a plane
/// count: X, Y, Yf and LINEAR.
fn i915_accepted_with_yf() -> Vec<u64> {
    accepted_modifiers(
        &offer(&i915_gen9()),
        |m| {
            if matches!(m, I915_Y_CCS | I915_YF_CCS) {
                2
            } else {
                1
            }
        },
        ScanoutLayout::Auto,
    )
}

/// The modifier that GBM picks from `list`: the first of its order of
/// preference, or the linear usage flag for an empty list.
fn gbm_pick(list: &[u64]) -> u64 {
    [I915_YF, I915_Y, I915_X, VC4_T_TILED]
        .into_iter()
        .chain(NV_BLOCKS.into_iter().rev())
        .chain([MOD_LINEAR])
        .find(|m| list.contains(m))
        .unwrap_or(MOD_INVALID)
}

/// Runs a walk on `adopted` after a failure with `first` (`None`: before a
/// buffer existed), as the display runs it. GBM picks with [`gbm_pick`],
/// and `passes` says which modifier the test-only commit takes. Returns
/// the list of each surface made and the adopted modifier.
fn walk(
    adopted: &[u64],
    first: Option<u64>,
    passes: impl Fn(u64) -> bool,
) -> (Vec<Vec<u64>>, Option<u64>) {
    let mut refused = Vec::new();
    let mut failed = first;
    let mut after = None;
    let mut made = 0;
    let mut lists = Vec::new();
    while let Some((step, list)) = walk_step(adopted, &refused, failed, after, made, 0) {
        refused.extend(failed);
        after = Some(step);
        made += 1;
        let pick = gbm_pick(&list);
        lists.push(list);
        if passes(pick) {
            return (lists, Some(pick));
        }
        failed = Some(pick);
    }
    (lists, None)
}

#[test]
fn a_refused_y_tiled_buffer_walks_to_the_list_without_y() {
    assert_eq!(
        walk_step(&i915_accepted(), &[], Some(I915_Y), None, 0, 0),
        Some((WalkStep::WithoutRefused, vec![I915_X, MOD_LINEAR]))
    );
}

#[test]
fn interlace_on_i915_with_iris_walks_from_y_to_x() {
    let (lists, adopted) = walk(&i915_accepted(), Some(I915_Y), |m| m != I915_Y);
    assert_eq!(lists, [vec![I915_X, MOD_LINEAR]]);
    assert_eq!(adopted, Some(I915_X));
}

#[test]
fn the_walk_reaches_each_tiled_layout_before_linear() {
    let (lists, adopted) = walk(&i915_accepted_with_yf(), Some(I915_Y), |m| m == I915_X);
    assert_eq!(
        lists,
        [vec![I915_X, I915_YF, MOD_LINEAR], vec![I915_X, MOD_LINEAR],]
    );
    assert_eq!(adopted, Some(I915_X));
}

#[test]
fn a_walk_where_every_tiled_layout_fails_ends_on_linear() {
    let (lists, adopted) = walk(&i915_accepted_with_yf(), Some(I915_Y), is_linear);
    assert_eq!(
        lists,
        [
            vec![I915_X, I915_YF, MOD_LINEAR],
            vec![I915_X, MOD_LINEAR],
            vec![MOD_LINEAR],
        ]
    );
    assert_eq!(adopted, Some(MOD_LINEAR));
}

#[test]
fn a_walk_where_every_step_fails_makes_its_bound_and_ends() {
    let (lists, adopted) = walk(&i915_accepted_with_yf(), Some(I915_Y), |_| false);
    assert_eq!(lists.len(), 3);
    assert_eq!(lists[2], [MOD_LINEAR]);
    assert_eq!(adopted, None);
}

#[test]
fn a_plane_with_many_tiled_layouts_reaches_linear_within_the_bound() {
    let accepted = accepted_modifiers(&offer(&nouveau()), |_| 1, ScanoutLayout::Auto);
    let (lists, adopted) = walk(&accepted, Some(NV_BLOCK_5), is_linear);
    assert_eq!(
        lists,
        [
            vec![
                NV_BLOCK_0, NV_BLOCK_1, NV_BLOCK_2, NV_BLOCK_3, NV_BLOCK_4, MOD_LINEAR
            ],
            vec![NV_BLOCK_0, NV_BLOCK_1, NV_BLOCK_2, NV_BLOCK_3, MOD_LINEAR],
            vec![MOD_LINEAR],
        ]
    );
    assert_eq!(lists.len(), usize::try_from(WALK_SURFACES_MAX).unwrap());
    assert_eq!(adopted, Some(MOD_LINEAR));
}

#[test]
fn the_last_surface_of_a_walk_is_the_linear_list() {
    let accepted = i915_accepted_with_yf();
    assert_eq!(
        walk_step(
            &accepted,
            &[I915_Y],
            Some(I915_YF),
            Some(WalkStep::WithoutRefused),
            WALK_SURFACES_MAX - 1,
            0
        ),
        Some((WalkStep::Linear, vec![MOD_LINEAR]))
    );
}

#[test]
fn a_step_that_fails_with_no_buffer_goes_straight_to_linear() {
    assert_eq!(
        walk_step(
            &i915_accepted_with_yf(),
            &[I915_Y],
            None,
            Some(WalkStep::WithoutRefused),
            1,
            0
        ),
        Some((WalkStep::Linear, vec![MOD_LINEAR]))
    );
}

#[test]
fn the_walk_ends_after_the_linear_step() {
    assert_eq!(
        walk_step(
            &i915_accepted(),
            &[I915_Y],
            Some(MOD_LINEAR),
            Some(WalkStep::Linear),
            2,
            0
        ),
        None
    );
    assert_eq!(
        walk_step(&i915_accepted(), &[], None, Some(WalkStep::Linear), 1, 0),
        None
    );
}

#[test]
fn a_walk_from_an_adopted_list_never_goes_back_to_the_refused_layout() {
    let adopted = [I915_X, I915_YF, MOD_LINEAR];
    let (step, list) = walk_step(&adopted, &[], Some(I915_X), None, 0, 1).unwrap();
    assert_eq!(step, WalkStep::WithoutRefused);
    assert!(
        !list.contains(&I915_Y) && !list.contains(&I915_X),
        "{list:?}"
    );
}

#[test]
fn a_step_that_equals_the_linear_list_is_the_linear_step() {
    assert_eq!(
        walk_step(
            &[VC4_T_TILED, MOD_LINEAR],
            &[],
            Some(VC4_T_TILED),
            None,
            0,
            0
        ),
        Some((WalkStep::Linear, vec![MOD_LINEAR]))
    );
}

#[test]
fn a_plane_with_no_linear_walks_to_the_usage_flag() {
    assert_eq!(
        walk_step(&[NV_BLOCK_0], &[], Some(NV_BLOCK_0), None, 0, 0),
        Some((WalkStep::Linear, Vec::new()))
    );
    let (lists, adopted) = walk(&[NV_BLOCK_0, NV_BLOCK_4], Some(NV_BLOCK_4), is_linear);
    assert_eq!(lists, [vec![NV_BLOCK_0], Vec::new()]);
    assert_eq!(adopted, Some(MOD_INVALID));
}

#[test]
fn a_refused_modifier_outside_the_list_goes_to_linear() {
    assert_eq!(
        walk_step(&[I915_X, MOD_LINEAR], &[], Some(I915_Y), None, 0, 0),
        Some((WalkStep::Linear, vec![MOD_LINEAR]))
    );
}

#[test]
fn linear_buffers_never_walk() {
    for failed in [MOD_LINEAR, MOD_INVALID] {
        assert_eq!(
            walk_step(&i915_accepted(), &[], Some(failed), None, 0, 0),
            None
        );
    }
    assert_eq!(walk_step(&[MOD_LINEAR], &[], None, None, 0, 0), None);
    assert_eq!(walk_step(&[], &[], None, None, 0, 0), None);
}

#[test]
fn a_failure_with_no_buffer_goes_to_the_linear_list() {
    assert_eq!(
        walk_step(&i915_accepted(), &[], None, None, 0, 0),
        Some((WalkStep::Linear, vec![MOD_LINEAR]))
    );
}

#[test]
fn a_walk_makes_at_most_its_bound_of_surfaces() {
    let accepted = i915_accepted_with_yf();
    assert!(walk_step(&accepted, &[], Some(I915_Y), None, WALK_SURFACES_MAX - 1, 0).is_some());
    assert_eq!(
        walk_step(&accepted, &[], Some(I915_Y), None, WALK_SURFACES_MAX, 0),
        None
    );
}

#[test]
fn a_session_adopts_at_most_its_bound_of_surfaces() {
    let accepted = i915_accepted();
    assert!(
        walk_step(
            &accepted,
            &[],
            Some(I915_Y),
            None,
            0,
            LAYOUT_SURFACES_MAX - 1
        )
        .is_some()
    );
    assert_eq!(
        walk_step(&accepted, &[], Some(I915_Y), None, 0, LAYOUT_SURFACES_MAX),
        None
    );
}

#[test]
fn a_forced_walk_makes_the_linear_list_under_the_bound() {
    assert_eq!(forced_step(&[MOD_LINEAR], 0), Some(vec![MOD_LINEAR]));
    assert_eq!(forced_step(&[], 0), Some(Vec::new()));
    assert_eq!(
        forced_step(&i915_accepted(), LAYOUT_SURFACES_MAX - 1),
        Some(vec![MOD_LINEAR])
    );
    assert_eq!(forced_step(&[MOD_LINEAR], LAYOUT_SURFACES_MAX), None);
}

#[test]
fn the_walk_line_says_what_failed_and_what_comes_next() {
    assert_eq!(
        walk_line(
            ScanoutStep::TestCommit,
            Some(I915_Y),
            "Invalid argument (os error 22)",
            &[I915_X, MOD_LINEAR]
        ),
        "the test-only commit of the mode failed with the scanout buffers intel:0x2 \
         (Invalid argument (os error 22)); the next scanout buffers ask for [intel:0x1, linear]"
    );
    assert_eq!(
        walk_line(ScanoutStep::Buffers, None, "e", &[MOD_LINEAR]),
        "making the scanout buffers failed (e); the next scanout buffers ask for [linear]"
    );
    assert_eq!(
        walk_line(ScanoutStep::FirstFramebuffer, None, "e", &[]),
        "the first framebuffer of the scanout buffers failed (e); the next scanout buffers \
         ask for [linear by the usage flag]"
    );
}

#[test]
fn a_failed_open_with_linear_buffers_opens_again_with_the_layouts_of_the_plane() {
    assert_eq!(
        open_retry_layout(ScanoutLayout::Linear),
        Some(ScanoutLayout::Auto)
    );
}

#[test]
fn a_failed_open_with_the_layouts_of_the_plane_is_final() {
    assert_eq!(open_retry_layout(ScanoutLayout::Auto), None);
}

#[test]
fn the_retry_line_gives_the_first_error() {
    assert_eq!(
        open_retry_line("no buffer"),
        "the open with linear scanout buffers failed (no buffer); \
         the display opened again with the layouts of the plane"
    );
}

#[test]
fn refused_linear_buffers_of_the_setting_walk_over_the_tiled_layouts_of_auto() {
    let auto = i915_accepted();
    let first = setting_walk_step(ScanoutLayout::Linear, &auto, &[], Some(MOD_LINEAR), 0, 0);
    assert_eq!(first, Some(vec![I915_X, I915_Y]));
    assert_eq!(
        setting_walk_step(
            ScanoutLayout::Linear,
            &auto,
            &[MOD_LINEAR],
            Some(I915_Y),
            1,
            0
        ),
        Some(vec![I915_X])
    );
}

#[test]
fn the_walk_of_the_setting_makes_no_linear_step() {
    let auto = i915_accepted();
    assert_eq!(
        setting_walk_step(
            ScanoutLayout::Linear,
            &auto,
            &[MOD_LINEAR, I915_Y],
            Some(I915_X),
            2,
            0
        ),
        None
    );
    assert_eq!(
        setting_walk_step(ScanoutLayout::Linear, &auto, &[MOD_LINEAR], None, 1, 0),
        None
    );
}

#[test]
fn only_refused_linear_buffers_of_the_setting_start_its_walk() {
    let auto = i915_accepted();
    assert_eq!(
        setting_walk_step(ScanoutLayout::Auto, &auto, &[], Some(MOD_LINEAR), 0, 0),
        None
    );
    assert_eq!(
        setting_walk_step(ScanoutLayout::Linear, &auto, &[], Some(I915_Y), 0, 0),
        None
    );
    assert_eq!(
        setting_walk_step(ScanoutLayout::Linear, &auto, &[], None, 0, 0),
        None
    );
    assert_eq!(
        setting_walk_step(
            ScanoutLayout::Linear,
            &[MOD_LINEAR],
            &[],
            Some(MOD_LINEAR),
            0,
            0
        ),
        None
    );
    assert_eq!(
        setting_walk_step(
            ScanoutLayout::Linear,
            &auto,
            &[],
            Some(MOD_LINEAR),
            0,
            LAYOUT_SURFACES_MAX
        ),
        None
    );
}

#[test]
fn the_display_keeps_the_last_walk_lines() {
    let mut lines = Vec::new();
    for n in 0..WALK_LINES_MAX + 3 {
        push_walk_line(&mut lines, format!("line {n}"));
    }
    assert_eq!(lines.len(), WALK_LINES_MAX);
    assert_eq!(lines.first().map(String::as_str), Some("line 3"));
    assert_eq!(
        lines.last().cloned(),
        Some(format!("line {}", WALK_LINES_MAX + 2))
    );
}
