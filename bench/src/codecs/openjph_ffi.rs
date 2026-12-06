unsafe extern "C" {
    pub fn ojph_shim_encode(
        samples: *const u16,
        width: u32,
        height: u32,
        comps: u32,
        bits: u32,
        decompositions: u32,
        block_w: u32,
        block_h: u32,
        rpcl: i32,
        color_transform: i32,
        out: *mut *mut u8,
        out_len: *mut usize,
    ) -> i32;
    pub fn ojph_shim_decode(data: *const u8, len: usize, samples: *mut u16, width: u32, height: u32, comps: u32)
    -> i32;
    pub fn ojph_shim_free(p: *mut u8);
}
