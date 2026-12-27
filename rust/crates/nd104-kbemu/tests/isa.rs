//! ISA tests: assemble small programs with llvm-mc, run them on the core, check registers.
use nd104_kbemu::cpu::{Bus, Cpu};
use std::process::Command;

struct Ram(Vec<u8>);
impl Bus for Ram {
    fn read(&mut self, a: u32, s: u8) -> Result<u32, ()> {
        let a = a as usize;
        if a + s as usize > self.0.len() {
            return Err(());
        }
        let mut v = 0u32;
        for i in 0..s as usize {
            v |= (self.0[a + i] as u32) << (8 * i);
        }
        Ok(v)
    }
    fn write(&mut self, a: u32, s: u8, v: u32) -> Result<(), ()> {
        let a = a as usize;
        if a + s as usize > self.0.len() {
            return Err(());
        }
        for i in 0..s as usize {
            self.0[a + i] = (v >> (8 * i)) as u8;
        }
        Ok(())
    }
}

fn assemble(src: &str) -> Vec<u8> {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("kbemu-isa-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let s = dir.join("t.s");
    let o = dir.join("t.o");
    let b = dir.join("t.bin");
    std::fs::write(&s, format!(".option norelax\n.text\n{src}\n")).unwrap();
    let ok = Command::new("llvm-mc")
        .args(["-triple=riscv32", "-mattr=+m,+a,+c,+zba,+zbb,+zbs,+xwchc,+zicsr", "-filetype=obj", "-o"])
        .arg(&o)
        .arg(&s)
        .status()
        .unwrap();
    assert!(ok.success(), "assemble failed");
    let ok = Command::new("llvm-objcopy").args(["-O", "binary", "-j", ".text"]).arg(&o).arg(&b).status().unwrap();
    assert!(ok.success());
    std::fs::read(&b).unwrap()
}

/// Run until ebreak (with mtvec = 0 meaning: stop at the breakpoint exception).
fn run(src: &str) -> Cpu {
    let code = assemble(src);
    let mut ram = Ram(vec![0; 0x10000]);
    ram.0[..code.len()].copy_from_slice(&code);
    let mut cpu = Cpu::new();
    cpu.x[2] = 0xF000;
    for _ in 0..100_000 {
        cpu.step(&mut ram);
        if let Some((t, pc)) = cpu.last_exception {
            assert_eq!(t.cause, 3, "unexpected exception {:?} at {:#x}", t, pc);
            return cpu;
        }
    }
    panic!("program did not finish");
}

fn check(src: &str, expect: &[(usize, u32)]) {
    let cpu = run(&format!("{src}\nebreak"));
    for &(r, v) in expect {
        assert_eq!(cpu.x[r], v, "x{r} = {:#x}, expected {:#x}\n{src}", cpu.x[r], v);
    }
}

#[test]
fn bitmanip() {
    check(
        "li a0, 0x00010000\n clz a1, a0\n ctz a2, a0\n li a3, 0xF0F0\n cpop a4, a3\n li a5, 0x80\n sext.b a6, a5\n li a7, 0x8000\n sext.h s2, a7\n li s3, 0x12345678\n zext.h s4, s3\n rev8 s5, s3\n rori s6, s3, 8\n li s7, 0x00100200\n orc.b s8, s7",
        &[(11, 15), (12, 16), (14, 8), (16, 0xffffff80), (18, 0xffff8000), (20, 0x5678), (21, 0x78563412), (22, 0x78123456), (24, 0x00ffff00)],
    );
    check(
        "li a0, 0x80000001\n li t0, 1\n rol a1, a0, t0\n li a2, 0xff\n li a3, 0x0f\n andn a4, a2, a3\n li a5, 0xfffffff0\n orn a6, zero, a5\n li t1, 5\n xnor a7, t1, t1",
        &[(11, 3), (14, 0xf0), (16, 0xf), (17, 0xffffffff)],
    );
    check(
        "li a0, -1\n li a1, 1\n min a2, a0, a1\n minu a3, a0, a1\n max a4, a0, a1\n maxu a5, a0, a1\n li t0, 3\n li t1, 10\n sh1add s2, t0, t1\n sh2add s3, t0, t1\n sh3add s4, t0, t1",
        &[(12, 0xffffffff), (13, 1), (14, 1), (15, 0xffffffff), (18, 16), (19, 22), (20, 34)],
    );
    check(
        "li t0, 5\n bset a0, zero, t0\n li a1, 0xff\n bclr a2, a1, zero\n li a3, 0x10\n li t1, 4\n bext a4, a3, t1\n li a5, 1\n binv a6, a5, zero\n bseti s2, zero, 31\n bclri s3, a1, 7\n bexti s4, a3, 4\n binvi s5, zero, 3",
        &[(10, 32), (12, 0xfe), (14, 1), (16, 0), (18, 0x80000000), (19, 0x7f), (20, 1), (21, 8)],
    );
}

#[test]
fn muldiv() {
    check(
        "li a0, -2\n li a1, 3\n mulh a2, a0, a1\n li t0, -1\n mulhu a3, t0, t0\n mulhsu a4, t0, t0\n li a5, -7\n li a6, 2\n div s2, a5, a6\n rem s3, a5, a6\n divu s4, a5, zero\n li s5, 0x80000000\n div s6, s5, t0\n rem s7, s5, t0\n mul s8, a0, a1\n remu s9, a5, zero",
        &[(12, 0xffffffff), (13, 0xfffffffe), (14, 0xffffffff), (18, (-3i32) as u32), (19, (-1i32) as u32), (20, 0xffffffff), (22, 0x80000000), (23, 0), (24, (-6i32) as u32), (25, (-7i32) as u32)],
    );
}

#[test]
fn wch_compressed_mem() {
    // byte/half stores and loads through the Xwchc forms, cross-checked with normal loads
    check(
        "li a1, 0x8000\n li a0, 0x1ab\n qk.c.sb a0, 31(a1)\n lbu a2, 31(a1)\n li a0, 0xbeef\n qk.c.sh a0, 62(a1)\n lhu a3, 62(a1)\n li a0, 0x77\n sb a0, 5(a1)\n qk.c.lbu a4, 5(a1)\n li a0, 0x1234\n sh a0, 10(a1)\n qk.c.lhu a5, 10(a1)",
        &[(12, 0xab), (13, 0xbeef), (14, 0x77), (15, 0x1234)],
    );
    check(
        "li a0, 0x5a\n qk.c.sbsp a0, 15(sp)\n lbu a1, 15(sp)\n li a0, 0x8765\n qk.c.shsp a0, 30(sp)\n lhu a2, 30(sp)\n qk.c.lbusp a3, 15(sp)\n qk.c.lhusp a4, 30(sp)",
        &[(11, 0x5a), (12, 0x8765), (13, 0x5a), (14, 0x8765)],
    );
}

#[test]
fn compressed_and_control() {
    check(
        "c.li a0, 5\n c.addi a0, -3\n c.slli a0, 4\n c.srli a0, 1\n c.mv a1, a0\n c.add a1, a0\n c.lui a2, 1\n c.andi a1, 0x18\n addi sp, sp, -16\n c.swsp a1, 12(sp)\n c.lwsp a3, 12(sp)\n c.addi16sp sp, 16\n c.addi4spn a4, sp, 8\n sub a4, a4, sp\n c.j 1f\n li a0, 99\n1: c.li s0, 0\n c.beqz s0, 2f\n li a0, 98\n2: jal ra, 3f\n j 4f\n3: c.jr ra\n4: nop",
        &[(10, 16), (11, 0), (12, 0x1000), (13, 0), (14, 8)],
    );
}

#[test]
fn atomics() {
    check(
        "li a0, 0x9000\n li t0, 7\n sw t0, 0(a0)\n li t1, 5\n amoadd.w a1, t1, (a0)\n lw a2, 0(a0)\n lr.w a3, (a0)\n li t2, 42\n sc.w a4, t2, (a0)\n lw a5, 0(a0)\n sc.w a6, t2, (a0)",
        &[(11, 7), (12, 12), (13, 12), (14, 0), (15, 42), (16, 1)],
    );
}

#[test]
fn hpe_interrupt_restores_registers() {
    // Handler (at 0x100) clobbers caller-saved regs without saving them (WCH-Interrupt-fast style)
    // and returns with mret; with HPE on, the interrupted code must see its registers intact.
    let code = assemble(
        "li a0, 11\n li t0, 22\n li a7, 33\n nop\n nop\n ebreak\n .org 0x100\n li a0, 0\n li t0, 0\n li a7, 0\n mret",
    );
    let mut ram = Ram(vec![0; 0x10000]);
    ram.0[..code.len()].copy_from_slice(&code);
    // vector table at 0x200, absolute address mode; entry 16 -> 0x100
    ram.write(0x200 + 16 * 4, 4, 0x100).unwrap();
    let mut cpu = Cpu::new();
    cpu.intsyscr = 3;
    cpu.mtvec = 0x200 | 3;
    cpu.mstatus = 0x88;
    for _ in 0..3 {
        cpu.step(&mut ram);
    }
    cpu.take_interrupt(&mut ram, 16, None);
    assert_eq!(cpu.pc, 0x100);
    assert!(!cpu.mie());
    for _ in 0..20 {
        cpu.step(&mut ram);
        if cpu.last_exception.is_some() {
            break;
        }
    }
    assert_eq!((cpu.x[10], cpu.x[5], cpu.x[17]), (11, 22, 33));
}

#[test]
fn wch_mcpy() {
    // memcpy(a0=0x8100, a1=0x8000, 7 bytes) via a2 = a1 + len; mcpy (0x50b6700f)
    check(
        "li a1, 0x8000\n li t0, 0x44332211\n sw t0, 0(a1)\n li t0, 0x88776655\n sw t0, 4(a1)\n li a0, 0x8100\n li a2, 7\n add a2, a2, a1\n .insn 4, 0x50b6700f\n lw a3, 0(a0)\n lw a4, 4(a0)",
        &[(13, 0x44332211), (14, 0x00776655), (10, 0x8100)],
    );
}
