//! Faults of the title itself (1.0.2.1), each mended by a few bytes before its code runs.

struct Fix {
    what: &'static str,
    rva: usize,
    before: &'static [u8],
    after: Vec<u8>,
}

/// The second grid of light probes takes the setting's own spacing, but no more than a limit in the
/// title's globals (+0x6b4dc88), and the outcome is written over that limit (+0x1eea8c7). It starts at
/// 32 pixels, the spacing of every global illumination setting but Ultra, which has 8: after Ultra was
/// chosen once, the lower settings got 8 too and cost what Ultra costs until the next start.
/// `mov r15d, [limit]` becomes `mov r15d, 32; nop`; neither touches the flags.
fn light_probes() -> Fix {
    Fix {
        what: "light probes keep their setting's own spacing after Ultra",
        rva: 0x1ee803f,
        before: &[0x44, 0x8b, 0x3d, 0x42, 0x5c, 0xc6, 0x04],
        after: vec![0x41, 0xbf, 32, 0, 0, 0, 0x90],
    }
}

fn wanted() -> Vec<Fix> {
    vec![light_probes()]
}

/// # Safety
/// The known 1.0.2.1 image is mapped at `base` and none of its code runs yet.
pub(super) unsafe fn apply(base: usize) {
    for fix in wanted() {
        // SAFETY: inside the known image; the bytes there are compared before any is written.
        match unsafe { jaxe_loader::callhook::patch_bytes(base + fix.rva, fix.before, &fix.after) }
        {
            Ok(()) => tracing::info!("title fix: {}", fix.what),
            Err(e) => tracing::warn!("title fix left out ({}): {e}", fix.what),
        }
    }
}

#[test]
fn light_probe_spacing_no_longer_reads_what_ultra_left() {
    let fix = light_probes();
    let way = i32::from_le_bytes(fix.before[3..].try_into().unwrap()) as usize;
    assert_eq!(
        fix.rva + fix.before.len() + way,
        0x6b4dc88,
        "the limit is what it loaded"
    );
    // mov r15d, imm32: the same register, from no memory.
    assert_eq!(fix.after[..2], [0x41, 0xbf]);
    assert_eq!(fix.after[2..6], 32u32.to_le_bytes());
    assert_eq!(fix.after.len(), fix.before.len());
}
