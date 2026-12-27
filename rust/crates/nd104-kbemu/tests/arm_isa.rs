//! ARM Thumb-2 core tests: assemble with llvm-mc (thumbv8m.main), run, check registers.
use nd104_kbemu::arm::Arm;
use nd104_kbemu::cpu::Bus;
use std::process::Command;

struct Ram(Vec<u8>);
impl Bus for Ram {
    fn read(&mut self, a: u32, s: u8) -> Result<u32, ()> {
        let a = a as usize;
        if a + s as usize > self.0.len() { return Err(()); }
        Ok((0..s as usize).fold(0, |v, i| v | (self.0[a + i] as u32) << (8 * i)))
    }
    fn write(&mut self, a: u32, s: u8, v: u32) -> Result<(), ()> {
        let a = a as usize;
        if a + s as usize > self.0.len() { return Err(()); }
        for i in 0..s as usize { self.0[a + i] = (v >> (8 * i)) as u8; }
        Ok(())
    }
}

fn assemble(src: &str) -> Vec<u8> {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("kbemu-arm-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (s, o, b) = (dir.join("t.s"), dir.join("t.o"), dir.join("t.bin"));
    std::fs::write(&s, format!(".syntax unified\n.thumb\n.text\n{src}\n")).unwrap();
    assert!(Command::new("llvm-mc").args(["-triple=thumbv8m.main-none-eabihf", "-mattr=+dsp,+fp-armv8d16sp", "-filetype=obj", "-o"]).arg(&o).arg(&s).status().unwrap().success());
    assert!(Command::new("llvm-objcopy").args(["-O", "binary", "-j", ".text"]).arg(&o).arg(&b).status().unwrap().success());
    std::fs::read(b).unwrap()
}

/// Program ends with `bkpt`.
fn run(src: &str) -> Arm {
    let code = assemble(&format!("{src}\n bkpt #0"));
    let mut ram = Ram(vec![0; 0x20000]);
    ram.0[0x1000..0x1000 + code.len()].copy_from_slice(&code);
    let mut c = Arm::new();
    c.r[13] = 0x1f000;
    c.msp = 0x1f000;
    c.r[15] = 0x1000;
    for _ in 0..10000 {
        match c.step(&mut ram) {
            Ok(_) => {}
            Err(e) if e.0.starts_with("BKPT") => return c,
            Err(e) => panic!("{}\n{src}", e.0),
        }
    }
    panic!("no bkpt");
}

fn check(src: &str, exp: &[(usize, u32)]) {
    let c = run(src);
    for &(r, v) in exp {
        assert_eq!(c.r[r], v, "r{r} = {:#x}, expected {v:#x}\n{src}", c.r[r]);
    }
}

#[test]
fn data_processing() {
    check("movs r0, #5\n adds r1, r0, #3\n subs r2, r1, r0\n mov.w r3, #0xff00ff00\n movw r4, #0x1234\n movt r4, #0xabcd\n orr r5, r0, #0x100\n bic r6, r3, #0xff000000\n eor r7, r4, r4\n rsb r8, r0, #10\n add r9, r0, r1, lsl #2",
        &[(0, 5), (1, 8), (2, 3), (3, 0xff00ff00), (4, 0xabcd1234), (5, 0x105), (6, 0x0000ff00), (7, 0), (8, 5), (9, 37)]);
    check("mov r0, #0x80000000\n asrs r1, r0, #4\n lsrs r2, r0, #31\n movs r3, #1\n rors r4, r3, #1\n mvn r5, #0\n clz r6, r3\n rbit r7, r3\n rev r8, r4\n ubfx r9, r5, #4, #8\n sbfx r10, r0, #28, #4\n movs r11, #0\n bfi r11, r5, #8, #4",
        &[(1, 0xf8000000), (2, 1), (4, 0x80000000), (5, 0xffffffff), (6, 31), (7, 0x80000000), (8, 0x80), (9, 0xff), (10, 0xfffffff8), (11, 0xf00)]);
}

#[test]
fn flags_and_it() {
    check("movs r0, #3\n cmp r0, #3\n ite eq\n moveq r1, #1\n movne r1, #2\n cmp r0, #4\n it lt\n movlt r2, #7\n mov r3, #0\n cmp r0, #2\n it le\n movle r3, #9\n mvn r4, #0\n adds r4, r4, #1\n ite cs\n movcs r5, #1\n movcc r5, #2",
        &[(1, 1), (2, 7), (3, 0), (5, 1)]);
}

#[test]
fn mul_div() {
    check("mov r0, #-7\n mov r1, #2\n sdiv r2, r0, r1\n udiv r3, r1, r1\n mul r4, r0, r1\n mla r5, r0, r1, r1\n mls r6, r0, r1, r1\n umull r7, r8, r0, r1\n smull r9, r10, r0, r1\n movs r11, #0\n udiv r12, r1, r11",
        &[(2, (-3i32) as u32), (3, 1), (4, (-14i32) as u32), (5, (-12i32) as u32), (6, 16), (7, 0xfffffff2), (8, 1), (9, 0xfffffff2), (10, 0xffffffff), (12, 0)]);
}

#[test]
fn memory_and_stack() {
    check("ldr r0, =0x10000\n mov r1, #0x11\n str r1, [r0]\n strb r1, [r0, #4]\n strh r1, [r0, #6]\n ldr r2, [r0], #4\n ldrb r3, [r0]\n ldrh r4, [r0, #2]!\n mov r5, #0xaa\n push {r1, r5, lr}\n pop {r6, r7}\n add sp, #4\n ldr r8, =0x10100\n mov r9, #1\n mov r10, #2\n stmia r8!, {r9, r10}\n ldmdb r8, {r11, r12}\n ldrsb r1, [r0, #-6]",
        &[(2, 0x11), (3, 0x11), (4, 0x11), (0, 0x10006), (6, 0x11), (7, 0xaa), (11, 1), (12, 2)]);
    check("ldr r0, =0x10200\n mov r1, #5\n mov r2, #6\n strd r1, r2, [r0, #8]\n ldrd r3, r4, [r0, #8]\n ldrex r5, [r0, #8]\n strex r6, r2, [r0, #8]\n ldr r7, [r0, #8]\n strex r8, r1, [r0, #8]",
        &[(3, 5), (4, 6), (5, 5), (6, 0), (7, 6), (8, 1)]);
}

#[test]
fn branches_and_tables() {
    check("movs r0, #2\n tbb [pc, r0]\n.byte (1f-.-4+2)/2-1+1\n.byte (2f-.-4+1)/2\n.byte (3f-.-4)/2+1\n.byte 0\n1: movs r1, #1\n b 4f\n2: movs r1, #2\n b 4f\n3: movs r1, #3\n4: movs r2, #0\n cbz r2, 5f\n movs r3, #1\n5: bl 6f\n b 7f\n6: movs r4, #4\n bx lr\n7: nop",
        &[(4, 4)]);
}

#[test]
fn dsp_and_vfp() {
    check("ldr r0, =0x00030002\n ldr r1, =0x00050004\n smlad r2, r0, r1, r0\n uxtb r3, r1\n sxth r4, r0\n uxtab r5, r0, r1\n ssat r6, #8, r1\n usat r7, #4, r1\n smulbb r8, r0, r1",
        &[(2, 8 + 15 + 0x00030002), (3, 4), (4, 2), (5, 0x00030006), (6, 127), (7, 15), (8, 8)]);
    check("mov r0, #3\n vmov s0, r0\n vcvt.f32.s32 s1, s0\n vmov.f32 s2, #0.5\n vmul.f32 s3, s1, s2\n vadd.f32 s4, s3, s1\n vcvt.s32.f32 s5, s4\n vmov r1, s5\n vcmp.f32 s4, s1\n vmrs APSR_nzcv, fpscr\n ite gt\n movgt r2, #1\n movle r2, #2\n vdiv.f32 s6, s1, s2\n vcvt.u32.f32 s7, s6\n vmov r3, s7",
        &[(1, 4), (2, 1), (3, 6)]);
}

#[test]
fn exceptions_stack_and_return() {
    // handler at 0x1400 clobbers r0-r3, r12 and returns via bx lr (EXC_RETURN)
    let code = assemble("movs r0, #1\n movs r1, #2\n movs r2, #3\n nop\n nop\n bkpt #0\n .org 0x400\n movs r0, #0\n movs r1, #0\n movs r2, #0\n bx lr");
    let mut ram = Ram(vec![0; 0x20000]);
    ram.0[0x1000..0x1000 + code.len()].copy_from_slice(&code);
    ram.write(0x0000 + 4 * 15, 4, 0x1401).unwrap(); // SysTick vector at VTOR=0
    let mut c = Arm::new();
    c.r[13] = 0x1f000;
    c.msp = 0x1f000;
    c.r[15] = 0x1000;
    for _ in 0..3 { c.step(&mut ram).unwrap(); }
    c.exception_entry(&mut ram, 15, 0).unwrap();
    assert_eq!(c.ipsr, 15);
    let mut returned = None;
    for _ in 0..10 {
        match c.step(&mut ram) { Ok(Some(n)) => { returned = Some(n); break; } Ok(None) => {}, Err(e) => panic!("{}", e.0) }
    }
    assert_eq!(returned, Some(15));
    assert_eq!((c.r[0], c.r[1], c.r[2], c.ipsr, c.r[13]), (1, 2, 3, 0, 0x1f000));
}
