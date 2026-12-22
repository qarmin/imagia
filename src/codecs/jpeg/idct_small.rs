//! Inverse DCTs for the 3x3, 5x5, 6x6, 7x7, 10x10, 12x12 and 14x14 output blocks (`jpeg_idct_7x7` and friends of
//! libjpeg-turbo's `jidctint.c`), so scaling by 3/8, 5/8, 3/4 and 7/8 gives its numbers. Chroma of subsampled files
//! gets the doubled size (10, 12, 14) that spares upsampling it.

use super::dec::{CONST_BITS, PASS1_BITS, clamp_sample};

const FINAL_BITS: i32 = CONST_BITS + PASS1_BITS + 3;
const ROW_BITS: i32 = CONST_BITS - PASS1_BITS;

const fn fix(x: f64) -> i64 {
    (x * (1_i64 << CONST_BITS) as f64 + 0.5) as i64
}

#[inline(always)]
fn mul(v: i64, c: i64) -> i64 {
    v * c
}

#[inline(always)]
fn start(dc: i64, shift: i32) -> i64 {
    (dc << CONST_BITS) + (1 << (shift - 1))
}

/// One 1-D pass over `v` (the first pass rounds to `ROW_BITS`, the second to the final samples).
type Kernel<const N: usize> = fn([i64; 8], bool) -> [i64; N];

#[inline(always)]
fn run<const N: usize>(block: &[i16; 64], q: &[i32; 64], out: &mut [u8], stride: usize, kernel: Kernel<N>) {
    let cols = N.min(8);
    let mut ws = [[0_i64; 8]; N];
    for col in 0..cols {
        let v = core::array::from_fn(|r| {
            if r < cols {
                i64::from(block[r * 8 + col]) * i64::from(q[r * 8 + col])
            } else {
                0
            }
        });
        for (r, o) in kernel(v, true).into_iter().enumerate() {
            ws[r][col] = o;
        }
    }
    for (r, row) in ws.into_iter().enumerate() {
        for (c, o) in kernel(row, false).into_iter().enumerate() {
            out[r * stride + c] = clamp_sample(o as i32);
        }
    }
}

const fn shift_of(first: bool) -> i32 {
    if first { ROW_BITS } else { FINAL_BITS }
}

fn kernel_7(v: [i64; 8], first: bool) -> [i64; 7] {
    let sh = shift_of(first);
    let mut t13 = start(v[0], sh);
    let (z1, mut z2, z3) = (v[2], v[4], v[6]);
    let mut t10 = mul(z2 - z3, fix(0.881747734));
    let mut t12 = mul(z1 - z2, fix(0.314692123));
    let t11 = t10 + t12 + t13 - mul(z2, fix(1.841218003));
    let mut t0 = z1 + z3;
    z2 -= t0;
    t0 = mul(t0, fix(1.274162392)) + t13;
    t10 += t0 - mul(z3, fix(0.077722536));
    t12 += t0 - mul(z1, fix(2.470602249));
    t13 += mul(z2, fix(core::f64::consts::SQRT_2));

    let (z1, z2, z3) = (v[1], v[3], v[5]);
    let mut t1 = mul(z1 + z2, fix(0.935414347));
    let mut t2 = mul(z1 - z2, fix(0.170262339));
    let mut t0 = t1 - t2;
    t1 += t2;
    t2 = mul(z2 + z3, -fix(1.378756276));
    t1 += t2;
    let z2 = mul(z1 + z3, fix(0.613604268));
    t0 += z2;
    t2 += z2 + mul(z3, fix(1.870828693));
    [t10 + t0, t11 + t1, t12 + t2, t13, t12 - t2, t11 - t1, t10 - t0].map(|x| x >> sh)
}

fn kernel_6(v: [i64; 8], first: bool) -> [i64; 6] {
    let sh = shift_of(first);
    let t0 = start(v[0], sh);
    let t10 = mul(v[4], fix(core::f64::consts::FRAC_1_SQRT_2));
    let t1 = t0 + t10;
    let mut t11 = t0 - t10 - t10;
    if first {
        t11 >>= sh;
    }
    let t0 = mul(v[2], fix(1.224744871));
    let t10 = t1 + t0;
    let t12 = t1 - t0;

    let (z1, z2, z3) = (v[1], v[3], v[5]);
    let t1 = mul(z1 + z3, fix(0.366025404));
    let t0 = t1 + ((z1 + z2) << CONST_BITS);
    let t2 = t1 + ((z3 - z2) << CONST_BITS);
    let t1 = (z1 - z2 - z3) << if first { PASS1_BITS } else { CONST_BITS };
    let middle = |a: i64, b: i64| if first { a + b } else { (a + b) >> sh };
    [
        (t10 + t0) >> sh,
        middle(t11, t1),
        (t12 + t2) >> sh,
        (t12 - t2) >> sh,
        middle(t11, -t1),
        (t10 - t0) >> sh,
    ]
}

fn kernel_5(v: [i64; 8], first: bool) -> [i64; 5] {
    let sh = shift_of(first);
    let mut t12 = start(v[0], sh);
    let (t0, t1) = (v[2], v[4]);
    let z1 = mul(t0 + t1, fix(0.790569415));
    let z2 = mul(t0 - t1, fix(0.353553391));
    let z3 = t12 + z2;
    let t10 = z3 + z1;
    let t11 = z3 - z1;
    t12 -= z2 << 2;

    let (z2, z3) = (v[1], v[3]);
    let z1 = mul(z2 + z3, fix(0.831253876));
    let t0 = z1 + mul(z2, fix(0.513743148));
    let t1 = z1 - mul(z3, fix(2.176250899));
    [t10 + t0, t11 + t1, t12, t11 - t1, t10 - t0].map(|x| x >> sh)
}

fn kernel_3(v: [i64; 8], first: bool) -> [i64; 3] {
    let sh = shift_of(first);
    let t0 = start(v[0], sh);
    let t12 = mul(v[2], fix(core::f64::consts::FRAC_1_SQRT_2));
    let t10 = t0 + t12;
    let t2 = t0 - t12 - t12;
    let t0 = mul(v[1], fix(1.224744871));
    [t10 + t0, t2, t10 - t0].map(|x| x >> sh)
}

fn kernel_10(v: [i64; 8], first: bool) -> [i64; 10] {
    let sh = shift_of(first);
    let mut z3 = start(v[0], sh);
    let z4 = v[4];
    let z1 = mul(z4, fix(1.144122806));
    let z2 = mul(z4, fix(0.437016024));
    let t10 = z3 + z1;
    let t11 = z3 - z2;
    let mut t22 = z3 - ((z1 - z2) << 1);
    if first {
        t22 >>= sh;
    }
    let (z2, z3b) = (v[2], v[6]);
    let z1 = mul(z2 + z3b, fix(0.831253876));
    let t12 = z1 + mul(z2, fix(0.513743148));
    let t13 = z1 - mul(z3b, fix(2.176250899));
    let (t20, t24, t21, t23) = (t10 + t12, t10 - t12, t11 + t13, t11 - t13);

    let (z1, z2, z3o, z4) = (v[1], v[3], v[5], v[7]);
    z3 = z3o << CONST_BITS;
    let t11 = z2 + z4;
    let t13 = z2 - z4;
    let t12 = mul(t13, fix(0.309016994));
    let z2 = mul(t11, fix(0.951056516));
    let z4 = z3 + t12;
    let t10 = mul(z1, fix(1.396802247)) + z2 + z4;
    let t14 = mul(z1, fix(0.221231742)) - z2 + z4;
    let z2 = mul(t11, fix(0.587785252));
    let z4 = z3 - t12 - (t13 << (CONST_BITS - 1));
    let t12 = if first {
        (z1 - t13 - z3o) << PASS1_BITS
    } else {
        ((z1 - t13) << CONST_BITS) - z3
    };
    let t11 = mul(z1, fix(1.260073511)) - z2 - z4;
    let t13 = mul(z1, fix(0.642039522)) - z2 + z4;
    let middle = |a: i64, b: i64| if first { a + b } else { (a + b) >> sh };
    [
        (t20 + t10) >> sh,
        (t21 + t11) >> sh,
        middle(t22, t12),
        (t23 + t13) >> sh,
        (t24 + t14) >> sh,
        (t24 - t14) >> sh,
        (t23 - t13) >> sh,
        middle(t22, -t12),
        (t21 - t11) >> sh,
        (t20 - t10) >> sh,
    ]
}

fn kernel_12(v: [i64; 8], first: bool) -> [i64; 12] {
    let sh = shift_of(first);
    let z3 = start(v[0], sh);
    let z4 = mul(v[4], fix(1.224744871));
    let t10 = z3 + z4;
    let t11 = z3 - z4;
    let z1 = v[2];
    let z4 = mul(z1, fix(1.366025404));
    let z1 = z1 << CONST_BITS;
    let z2 = v[6] << CONST_BITS;
    let t12 = z1 - z2;
    let t21 = z3 + t12;
    let t24 = z3 - t12;
    let t12 = z4 + z2;
    let t20 = t10 + t12;
    let t25 = t10 - t12;
    let t12 = z4 - z1 - z2;
    let t22 = t11 + t12;
    let t23 = t11 - t12;

    let (z1, z2, z3, z4) = (v[1], v[3], v[5], v[7]);
    let c541 = fix(0.541196100);
    let t11 = mul(z2, fix(1.306562965));
    let t14 = mul(z2, -c541);
    let t10 = z1 + z3;
    let t15 = mul(t10 + z4, fix(0.860918669));
    let t12 = t15 + mul(t10, fix(0.261052384));
    let t10 = t12 + t11 + mul(z1, fix(0.280143716));
    let t13 = mul(z3 + z4, -fix(1.045510580));
    let t12 = t12 + t13 + t14 - mul(z3, fix(1.478575242));
    let t13 = t13 + t15 - t11 + mul(z4, fix(1.586706681));
    let t15 = t15 + t14 - mul(z1, fix(0.676326758)) - mul(z4, fix(1.982889723));
    let z1 = z1 - z4;
    let z2 = z2 - z3;
    let z3 = mul(z1 + z2, c541);
    let t11 = z3 + mul(z1, fix(0.765366865));
    let t14 = z3 - mul(z2, fix(1.847759065));
    [
        t20 + t10,
        t21 + t11,
        t22 + t12,
        t23 + t13,
        t24 + t14,
        t25 + t15,
        t25 - t15,
        t24 - t14,
        t23 - t13,
        t22 - t12,
        t21 - t11,
        t20 - t10,
    ]
    .map(|x| x >> sh)
}

fn kernel_14(v: [i64; 8], first: bool) -> [i64; 14] {
    let sh = shift_of(first);
    let mut z1 = start(v[0], sh);
    let z4 = v[4];
    let z2 = mul(z4, fix(1.274162392));
    let z3 = mul(z4, fix(0.314692123));
    let z4 = mul(z4, fix(0.881747734));
    let t10 = z1 + z2;
    let t11 = z1 + z3;
    let t12 = z1 - z4;
    let mut t23 = z1 - ((z2 + z3 - z4) << 1);
    if first {
        t23 >>= sh;
    }
    z1 = v[2];
    let z2 = v[6];
    let z3 = mul(z1 + z2, fix(1.105676686));
    let t13 = z3 + mul(z1, fix(0.273079590));
    let t14 = z3 - mul(z2, fix(1.719280954));
    let t15 = mul(z1, fix(0.613604268)) - mul(z2, fix(1.378756276));
    let (t20, t26, t21, t25, t22, t24) = (t10 + t13, t10 - t13, t11 + t14, t11 - t14, t12 + t15, t12 - t15);

    let (mut z1, z2, z3, z4) = (v[1], v[3], v[5], v[7]);
    let z4s = z4 << CONST_BITS;
    let mut t14 = z1 + z3;
    let mut t11 = mul(z1 + z2, fix(1.334852607));
    let mut t12 = mul(t14, fix(1.197448846));
    let t10 = t11 + t12 + z4s - mul(z1, fix(1.126980169));
    t14 = mul(t14, fix(0.752406978));
    let mut t16 = t14 - mul(z1, fix(1.061150426));
    z1 -= z2;
    let mut t15 = mul(z1, fix(0.467085129)) - z4s;
    t16 += t15;
    let z1_odd = z1;
    let t13 = mul(z2 + z3, -fix(0.158341681)) - z4s;
    t11 += t13 - mul(z2, fix(0.424103948));
    t12 += t13 - mul(z3, fix(2.373959773));
    let t13 = mul(z3 - z2, fix(1.405321284));
    t14 += t13 + z4s - mul(z3, fix(1.6906431334));
    t15 += t13 + mul(z2, fix(0.674957567));
    let t13 = if first {
        (z1_odd + z4 - z3) << PASS1_BITS
    } else {
        ((z1_odd - z3) << CONST_BITS) + z4s
    };
    let middle = |a: i64, b: i64| if first { a + b } else { (a + b) >> sh };
    [
        (t20 + t10) >> sh,
        (t21 + t11) >> sh,
        (t22 + t12) >> sh,
        middle(t23, t13),
        (t24 + t14) >> sh,
        (t25 + t15) >> sh,
        (t26 + t16) >> sh,
        (t26 - t16) >> sh,
        (t25 - t15) >> sh,
        (t24 - t14) >> sh,
        middle(t23, -t13),
        (t22 - t12) >> sh,
        (t21 - t11) >> sh,
        (t20 - t10) >> sh,
    ]
}

pub(super) fn idct_7x7(block: &[i16; 64], q: &[i32; 64], out: &mut [u8], stride: usize) {
    run(block, q, out, stride, kernel_7);
}

pub(super) fn idct_6x6(block: &[i16; 64], q: &[i32; 64], out: &mut [u8], stride: usize) {
    run(block, q, out, stride, kernel_6);
}

pub(super) fn idct_5x5(block: &[i16; 64], q: &[i32; 64], out: &mut [u8], stride: usize) {
    run(block, q, out, stride, kernel_5);
}

pub(super) fn idct_3x3(block: &[i16; 64], q: &[i32; 64], out: &mut [u8], stride: usize) {
    run(block, q, out, stride, kernel_3);
}

pub(super) fn idct_10x10(block: &[i16; 64], q: &[i32; 64], out: &mut [u8], stride: usize) {
    run(block, q, out, stride, kernel_10);
}

pub(super) fn idct_12x12(block: &[i16; 64], q: &[i32; 64], out: &mut [u8], stride: usize) {
    run(block, q, out, stride, kernel_12);
}

pub(super) fn idct_14x14(block: &[i16; 64], q: &[i32; 64], out: &mut [u8], stride: usize) {
    run(block, q, out, stride, kernel_14);
}
