use crate::prelude::*;

use super::support::Write;

use super::arithmetic_encoder::ArithmeticEncoder;
use super::common::*;
use super::prediction::*;
use super::support::{ColorType, EncodingError, LittleEndian, WriteBytesExt};
use super::yuv::{convert_image_y, convert_image_yuv};
use super::{Frame, transform};

mod modes;
mod rate;
use rate::Steps;

/// Loop filter level for a quantiser step of 1, measured as bytes at equal PSNR and SSIMULACRA2.
const FILTER_PER_STEP: f64 = 0.3;
const FILTER_MAX: f64 = 63.0;
/// Index offsets of the quantisers, measured as bytes at equal PSNR: the chroma errors are amplified by the YUV to RGB matrix.
const UV_QUANT_DELTA: i8 = -7;
const Y2_QUANT_DELTA: i8 = 6;
/// Bits the empty blocks of a skipped macroblock cost without the skip flag, measured on photos and flat pictures.
const SKIPPED_BLOCK_BITS: f64 = 3.0;
mod tokens;
use tokens::{TokenStats, put_token};

// currently in decoder it actually stores this information on the macroblock but that's confusing
// because it doesn't update the macroblock, just the complexity values as we decode
// this is used as the complexity per 13.3 in the decoder
#[derive(Clone, Copy, Default)]
struct Complexity {
    y2: u8,
    y: [u8; 4],
    u: [u8; 2],
    v: [u8; 2],
}

impl Complexity {
    /// Marks the blocks of a macroblock without levels; the B mode has no Y2 block and keeps that flag.
    fn clear(&mut self, include_y2: bool) {
        self.y = [0; 4];
        self.u = [0; 2];
        self.v = [0; 2];
        if include_y2 {
            self.y2 = 0;
        }
    }
}

#[derive(Default)]
struct QuantizationIndices {
    yac_abs: u8,
    ydc_delta: Option<i8>,
    y2dc_delta: Option<i8>,
    y2ac_delta: Option<i8>,
    uvdc_delta: Option<i8>,
    uvac_delta: Option<i8>,
}

#[derive(Clone, Copy, Default)]
struct MacroblockInfo {
    luma_mode: LumaMode,
    // note ideally this would be on LumaMode::B
    // since that it's where it's valid but need to change the decoder to
    // work with that as well
    luma_bpred: Option<[IntraMode; 16]>,
    chroma_mode: ChromaMode,
    // whether the macroblock uses custom segment values
    // if None, will use the frame level values
    segment_id: Option<usize>,

    coeffs_skipped: bool,
}

type LumaYCoeffs = [i32; 16 * 16];

type ChromaCoeffs = [i32; 16 * 4];

/// Levels of the luma blocks in natural order; `y2` stays zero in the B mode.
struct LumaLevels {
    y2: [i32; 16],
    y: LumaYCoeffs,
}

/// The levels that the reconstruction used, which are the ones to write.
struct MacroblockLevels {
    luma: LumaLevels,
    u: ChromaCoeffs,
    v: ChromaCoeffs,
}

impl MacroblockLevels {
    fn all_zero(&self) -> bool {
        [&self.luma.y2[..], &self.luma.y, &self.u, &self.v]
            .into_iter()
            .flatten()
            .all(|&level| level == 0)
    }
}

/// Which blocks above and to the left have levels, for one plane of `N` by `N` blocks: the context of the first token.
#[derive(Clone, Copy)]
struct BlockContexts<const N: usize> {
    top: [u8; N],
    left: [u8; N],
}

impl<const N: usize> BlockContexts<N> {
    fn of(&self, index: usize) -> usize {
        usize::from(self.top[index % N] + self.left[index / N])
    }

    fn set(&mut self, index: usize, levels: &[i32]) {
        let coded = u8::from(levels.iter().any(|&level| level != 0));
        self.top[index % N] = coded;
        self.left[index / N] = coded;
    }
}

#[derive(Clone, Copy)]
enum ChromaPlane {
    U,
    V,
}

struct Vp8Encoder<W> {
    writer: W,
    frame: Frame,
    /// The encoder for the macroblock headers and the compressed frame header
    encoder: ArithmeticEncoder,
    segments: [Segment; MAX_SEGMENTS],

    macroblock_no_skip_coeff: Option<u8>,
    quantization_indices: QuantizationIndices,

    token_probs: TokenProbTables,
    rate_model: rate::RateModel,
    /// Set during the counting pass, which writes nothing.
    token_stats: Option<TokenStats>,
    /// Macroblocks without any level in the counting pass.
    skipped: usize,

    top_complexity: Vec<Complexity>,
    left_complexity: Complexity,

    top_b_pred: Vec<IntraMode>,
    left_b_pred: [IntraMode; 4],

    macroblock_width: u16,
    macroblock_height: u16,

    /// Partitions of encoders for the macroblock coefficient data
    partitions: Vec<ArithmeticEncoder>,

    // the left borders used in prediction
    left_border_y: [u8; 16 + 1],
    left_border_u: [u8; 8 + 1],
    left_border_v: [u8; 8 + 1],

    // the top borders used in prediction
    top_border_y: Vec<u8>,
    top_border_u: Vec<u8>,
    top_border_v: Vec<u8>,
}

impl<W: Write> Vp8Encoder<W> {
    fn new(writer: W, partitions: usize) -> Self {
        let segment = Segment::default();

        Self {
            writer,
            frame: Frame::default(),
            encoder: ArithmeticEncoder::new(),
            segments: [segment; MAX_SEGMENTS],

            macroblock_no_skip_coeff: None,
            quantization_indices: QuantizationIndices::default(),

            token_probs: Default::default(),
            token_stats: None,
            rate_model: rate::RateModel::new(&COEFF_PROBS),
            skipped: 0,

            top_complexity: Vec::new(),
            left_complexity: Complexity::default(),

            top_b_pred: Vec::new(),
            left_b_pred: [IntraMode::default(); 4],

            macroblock_width: 0,
            macroblock_height: 0,

            partitions: (0..partitions).map(|_| ArithmeticEncoder::new()).collect(),

            left_border_y: [0u8; 16 + 1],
            left_border_u: [0u8; 8 + 1],
            left_border_v: [0u8; 8 + 1],
            top_border_y: Vec::new(),
            top_border_u: Vec::new(),
            top_border_v: Vec::new(),
        }
    }

    /// Writes the uncompressed part of the frame header (9.1)
    fn write_uncompressed_frame_header(&mut self, partition_size: u32) -> Result<(), EncodingError> {
        let version = u32::from(self.frame.version);
        let for_display = if self.frame.for_display { 1 } else { 0 };

        let keyframe_bit = 0;
        let tag = (partition_size << 5) | (for_display << 4) | (version << 1) | (keyframe_bit);
        self.writer.write_u24::<LittleEndian>(tag)?;

        let magic_bytes_buffer: [u8; 3] = [0x9d, 0x01, 0x2a];
        self.writer.write_all(&magic_bytes_buffer)?;

        let width = self.frame.width & 0x3FFF;
        let height = self.frame.height & 0x3FFF;
        self.writer.write_u16::<LittleEndian>(width)?;
        self.writer.write_u16::<LittleEndian>(height)?;

        Ok(())
    }

    fn encode_compressed_frame_header(&mut self) {
        // if keyframe, color space must be 0
        self.encoder.write_literal(1, 0);
        // pixel type
        self.encoder.write_literal(1, 0);

        // segmentation is off
        self.encoder.write_flag(false);

        self.encoder.write_flag(self.frame.filter_type);
        self.encoder.write_literal(6, self.frame.filter_level);
        self.encoder.write_literal(3, self.frame.sharpness_level);

        // no loop filter adjustments
        self.encoder.write_flag(false);

        // partitions length must be 1, 2, 4 or 8, so value will be 0, 1, 2 or 3
        let partitions_value: u8 = self.partitions.len().ilog2().try_into().unwrap();
        self.encoder.write_literal(2, partitions_value);

        self.encode_quantization_indices();

        // refresh entropy probs
        self.encoder.write_literal(1, 0);

        self.encode_updated_token_probabilities();

        let mb_no_skip_coeff = if self.macroblock_no_skip_coeff.is_some() { 1 } else { 0 };
        self.encoder.write_literal(1, mb_no_skip_coeff);
        if let Some(prob_skip_false) = self.macroblock_no_skip_coeff {
            self.encoder.write_literal(8, prob_skip_false);
        }
    }

    fn write_partitions(&mut self) -> Result<(), EncodingError> {
        let partitions = core::mem::take(&mut self.partitions);
        let partitions_bytes: Vec<Vec<u8>> = partitions.into_iter().map(|x| x.flush_and_get_buffer()).collect();
        // write the sizes of the partitions if there's more than 1
        if partitions_bytes.len() > 1 {
            let (last, others) = partitions_bytes.split_last().expect("not empty");
            for partition in others {
                self.writer.write_u24::<LittleEndian>(partition.len() as u32)?;
            }
            for partition in others {
                self.writer.write_all(partition)?;
            }
            return self.writer.write_all(last).map_err(Into::into);
        }

        // write the final partition
        self.writer.write_all(&partitions_bytes[partitions_bytes.len() - 1])?;

        Ok(())
    }

    fn encode_quantization_indices(&mut self) {
        self.encoder.write_literal(7, self.quantization_indices.yac_abs);
        self.encoder
            .write_optional_signed_value(4, self.quantization_indices.ydc_delta);
        self.encoder
            .write_optional_signed_value(4, self.quantization_indices.y2dc_delta);
        self.encoder
            .write_optional_signed_value(4, self.quantization_indices.y2ac_delta);
        self.encoder
            .write_optional_signed_value(4, self.quantization_indices.uvdc_delta);
        self.encoder
            .write_optional_signed_value(4, self.quantization_indices.uvac_delta);
    }

    fn encode_updated_token_probabilities(&mut self) {
        for (i, is) in COEFF_UPDATE_PROBS.iter().enumerate() {
            for (j, js) in is.iter().enumerate() {
                for (k, ks) in js.iter().enumerate() {
                    for (l, prob) in ks.iter().enumerate() {
                        let new = self.token_probs[i][j][k][l];
                        let changed = new != COEFF_PROBS[i][j][k][l];
                        self.encoder.write_bool(changed, *prob);
                        if changed {
                            self.encoder.write_literal(8, new);
                        }
                    }
                }
            }
        }
    }

    fn write_macroblock_header(&mut self, macroblock_info: &MacroblockInfo, mbx: usize) {
        if let Some(prob) = self.macroblock_no_skip_coeff {
            self.encoder.write_bool(macroblock_info.coeffs_skipped, prob);
        }

        // encode macroblock info y mode using KEYFRAME_YMODE_TREE
        self.encoder.write_with_tree(
            &KEYFRAME_YMODE_TREE,
            &KEYFRAME_YMODE_PROBS,
            macroblock_info.luma_mode as i8,
        );

        match macroblock_info.luma_mode.into_intra() {
            None => {
                // 11.3 code each of the subblocks
                if let Some(bpred) = macroblock_info.luma_bpred {
                    for y in 0usize..4 {
                        let mut left = self.left_b_pred[y];
                        for x in 0usize..4 {
                            let top = self.top_b_pred[mbx * 4 + x];
                            let probs = &KEYFRAME_BPRED_MODE_PROBS[top as usize][left as usize];
                            let intra_mode = bpred[y * 4 + x];
                            self.encoder
                                .write_with_tree(&KEYFRAME_BPRED_MODE_TREE, probs, intra_mode as i8);
                            left = intra_mode;
                            self.top_b_pred[mbx * 4 + x] = intra_mode;
                        }
                        self.left_b_pred[y] = left;
                    }
                } else {
                    panic!("Invalid, can't set luma mode to B without setting preds");
                }
            }
            Some(intra_mode) => {
                for (left, top) in self
                    .left_b_pred
                    .iter_mut()
                    .zip(self.top_b_pred[4 * mbx..][..4].iter_mut())
                {
                    *left = intra_mode;
                    *top = intra_mode;
                }
            }
        }

        // encode macroblock info chroma mode
        self.encoder.write_with_tree(
            &KEYFRAME_UV_MODE_TREE,
            &KEYFRAME_UV_MODE_PROBS,
            macroblock_info.chroma_mode as i8,
        );
    }

    fn luma_contexts(&self, mbx: usize) -> BlockContexts<4> {
        BlockContexts {
            top: self.top_complexity[mbx].y,
            left: self.left_complexity.y,
        }
    }

    fn chroma_contexts(&self, plane: ChromaPlane, mbx: usize) -> BlockContexts<2> {
        let (top, left) = (&self.top_complexity[mbx], &self.left_complexity);
        match plane {
            ChromaPlane::U => BlockContexts { top: top.u, left: left.u },
            ChromaPlane::V => BlockContexts { top: top.v, left: left.v },
        }
    }

    fn y2_context(&self, mbx: usize) -> usize {
        usize::from(self.left_complexity.y2 + self.top_complexity[mbx].y2)
    }

    // 13 in specification, matches read_residual_data in the decoder
    fn encode_residual_data(&mut self, luma_mode: LumaMode, partition_index: usize, mbx: usize, levels: &MacroblockLevels) {
        let luma_plane = if luma_mode == LumaMode::B {
            Plane::YCoeff0
        } else {
            let context = self.y2_context(mbx);
            let coded = u8::from(self.encode_coefficients(&levels.luma.y2, partition_index, Plane::Y2, context));
            self.left_complexity.y2 = coded;
            self.top_complexity[mbx].y2 = coded;
            Plane::YCoeff1
        };

        let contexts = self.encode_blocks(&levels.luma.y, partition_index, luma_plane, self.luma_contexts(mbx));
        (self.top_complexity[mbx].y, self.left_complexity.y) = (contexts.top, contexts.left);
        let contexts = self.encode_blocks(&levels.u, partition_index, Plane::Chroma, self.chroma_contexts(ChromaPlane::U, mbx));
        (self.top_complexity[mbx].u, self.left_complexity.u) = (contexts.top, contexts.left);
        let contexts = self.encode_blocks(&levels.v, partition_index, Plane::Chroma, self.chroma_contexts(ChromaPlane::V, mbx));
        (self.top_complexity[mbx].v, self.left_complexity.v) = (contexts.top, contexts.left);
    }

    fn encode_blocks<const N: usize>(
        &mut self,
        levels: &[i32],
        partition_index: usize,
        plane: Plane,
        mut contexts: BlockContexts<N>,
    ) -> BlockContexts<N> {
        for (index, block) in levels.as_chunks::<16>().0.iter().enumerate() {
            self.encode_coefficients(block, partition_index, plane, contexts.of(index));
            contexts.set(index, block);
        }
        contexts
    }

    // encodes the coefficients which is the reverse procedure of read_coefficients in the decoder
    // returns whether there was any non-zero data in the block for the complexity
    fn encode_coefficients(&mut self, levels: &[i32; 16], partition_index: usize, plane: Plane, complexity: usize) -> bool {
        let encoder = &mut self.partitions[partition_index];

        let first_coeff = if plane == Plane::YCoeff1 { 1 } else { 0 };
        let probs = &self.token_probs[plane as usize];

        assert!(complexity <= 2);
        let mut complexity = complexity;

        let mut zigzag_block = [0i32; 16];
        for i in first_coeff..16 {
            zigzag_block[i] = levels[usize::from(ZIGZAG[i])];
        }

        // get index of last coefficient that isn't 0
        let end_of_block_index = if let Some(last_non_zero_index) = zigzag_block.iter().rev().position(|x| *x != 0) {
            (15 - last_non_zero_index) + 1
        } else {
            // if it's all 0s then the first block is end of block
            0
        };

        let mut skip_eob = false;

        for index in first_coeff..end_of_block_index {
            let coeff = zigzag_block[index];

            let band = usize::from(COEFF_BANDS[index]);
            let probabilities = &probs[band][complexity];
            let start_index_token_tree = if skip_eob { 2 } else { 0 };
            let token_tree = &DCT_TOKEN_TREE;
            let token_probs = probabilities;

            let token = match coeff.abs() {
                0 => {
                    put_token(encoder, &mut self.token_stats, (plane as usize, band, complexity), token_probs, DCT_0, start_index_token_tree);

                    // never going to have an end of block after a 0, so skip checking next coeff
                    skip_eob = true;
                    DCT_0
                }

                // just encode as literal
                literal @ 1..=4 => {
                    put_token(encoder, &mut self.token_stats, (plane as usize, band, complexity), token_probs, literal as i8, start_index_token_tree);

                    skip_eob = false;
                    literal as i8
                }

                // encode the category
                value => {
                    let category = match value {
                        5..=6 => DCT_CAT1,
                        7..=10 => DCT_CAT2,
                        11..=18 => DCT_CAT3,
                        19..=34 => DCT_CAT4,
                        35..=66 => DCT_CAT5,
                        67..=2048 => DCT_CAT6,
                        _ => unreachable!(),
                    };

                    put_token(encoder, &mut self.token_stats, (plane as usize, band, complexity), token_probs, category, start_index_token_tree);

                    let category_probs = PROB_DCT_CAT[(category - DCT_CAT1) as usize];

                    let extra = value - i32::from(DCT_CAT_BASE[(category - DCT_CAT1) as usize]);

                    let mut mask = if category == DCT_CAT6 {
                        1 << (11 - 1)
                    } else {
                        1 << (category - DCT_CAT1)
                    };

                    for &prob in category_probs.iter() {
                        if prob == 0 {
                            break;
                        }
                        let extra_bool = extra & mask > 0;
                        if self.token_stats.is_none() {
                            encoder.write_bool(extra_bool, prob);
                        }
                        mask >>= 1;
                    }

                    skip_eob = false;

                    category
                }
            };

            // encode sign if token is not zero
            if token != DCT_0 {
                // note flag means coeff is negative
                if self.token_stats.is_none() {
                    encoder.write_flag(!coeff.is_positive());
                }
            }

            complexity = match token {
                DCT_0 => 0,
                DCT_1 => 1,
                _ => 2,
            };
        }

        // encode end of block
        if end_of_block_index < 16 {
            let band_index = usize::max(first_coeff, end_of_block_index);
            let band = usize::from(COEFF_BANDS[band_index]);
            let probabilities = &probs[band][complexity];
            put_token(encoder, &mut self.token_stats, (plane as usize, band, complexity), probabilities, DCT_EOB, 0);
        }

        // whether the block has a non zero coefficient
        end_of_block_index > 0
    }

    fn reset_pass(&mut self) {
        let partitions = self.partitions.len();
        self.encoder = ArithmeticEncoder::new();
        self.partitions = (0..partitions).map(|_| ArithmeticEncoder::new()).collect();
        self.top_complexity = vec![Complexity::default(); usize::from(self.macroblock_width)];
        self.top_b_pred = vec![IntraMode::default(); 4 * usize::from(self.macroblock_width)];
        self.top_border_y = vec![127u8; usize::from(self.macroblock_width) * 16 + 4];
        self.top_border_u = vec![127u8; usize::from(self.macroblock_width) * 8];
        self.top_border_v = vec![127u8; usize::from(self.macroblock_width) * 8];
    }

    fn encode_macroblocks(&mut self) {
        // encode residual partitions first
        for mby in 0..self.macroblock_height {
            let partition_index = usize::from(mby) % self.partitions.len();
            // reset left complexity / bpreds for left of image
            self.left_complexity = Complexity::default();
            self.left_b_pred = [IntraMode::default(); 4];

            self.left_border_y = [129u8; 16 + 1];
            self.left_border_u = [129u8; 8 + 1];
            self.left_border_v = [129u8; 8 + 1];

            for mbx in 0..self.macroblock_width {
                let mut macroblock_info = self.choose_macroblock_info(mbx.into(), mby.into());
                let luma = self.transform_luma_block(mbx.into(), mby.into(), &macroblock_info);
                let (u, v) = self.transform_chroma_blocks(mbx.into(), mby.into(), macroblock_info.chroma_mode);
                let levels = MacroblockLevels { luma, u, v };
                let empty = levels.all_zero();
                let counting = self.token_stats.is_some();
                self.skipped += usize::from(counting && empty);
                macroblock_info.coeffs_skipped = empty && (counting || self.macroblock_no_skip_coeff.is_some());

                self.write_macroblock_header(&macroblock_info, mbx.into());

                if macroblock_info.coeffs_skipped {
                    self.left_complexity.clear(macroblock_info.luma_mode != LumaMode::B);
                    self.top_complexity[usize::from(mbx)].clear(macroblock_info.luma_mode != LumaMode::B);
                } else {
                    self.encode_residual_data(macroblock_info.luma_mode, partition_index, mbx.into(), &levels);
                }
            }
        }
    }

    fn encode_image(
        &mut self,
        data: &[u8],
        color: ColorType,
        width: u16,
        height: u16,
        lossy_quality: u8,
    ) -> Result<(), EncodingError> {
        let (y_bytes, u_bytes, v_bytes) = match color {
            ColorType::Rgb8 => convert_image_yuv::<3>(data, width, height),
            ColorType::Rgba8 => convert_image_yuv::<4>(data, width, height),
            ColorType::L8 => convert_image_y::<1>(data, width, height),
            ColorType::La8 => convert_image_y::<2>(data, width, height),
        };

        let bytes_per_pixel = match color {
            ColorType::L8 => 1,
            ColorType::La8 => 2,
            ColorType::Rgb8 => 3,
            ColorType::Rgba8 => 4,
        };
        assert_eq!(
            (u64::from(width) * u64::from(height)).saturating_mul(bytes_per_pixel),
            data.len() as u64,
            "width/height doesn't match data length of {} for the color type {:?}",
            data.len(),
            color
        );

        self.setup_encoding(lossy_quality, width, height, y_bytes, u_bytes, v_bytes);

        self.token_stats = Some(TokenStats::new());
        self.encode_macroblocks();
        self.token_probs = self.token_stats.take().map_or(COEFF_PROBS, |stats| stats.fitted());
        self.rate_model = rate::RateModel::new(&self.token_probs);
        self.reset_pass();
        let total = usize::from(self.macroblock_width) * usize::from(self.macroblock_height);
        let skipped = self.skipped;
        let share = skipped as f64 / total.max(1) as f64;
        let flag_bits = if skipped == 0 || skipped == total {
            0.0
        } else {
            -(share * share.log2() + (1.0 - share) * (1.0 - share).log2()) * total as f64
        };
        self.macroblock_no_skip_coeff = (skipped as f64 * SKIPPED_BLOCK_BITS > flag_bits && skipped > 0)
            .then(|| ((total - skipped) * 256 / total).clamp(1, 255) as u8);

        self.encode_compressed_frame_header();
        self.encode_macroblocks();

        let compressed_header_encoder = core::mem::take(&mut self.encoder);
        let compressed_header_bytes = compressed_header_encoder.flush_and_get_buffer();

        self.write_uncompressed_frame_header(compressed_header_bytes.len() as u32)?;

        self.writer.write_all(&compressed_header_bytes)?;

        self.write_partitions()?;

        Ok(())
    }

    // sets up the encoding of the encoder by setting all the encoder params based on the width and height
    fn setup_encoding(
        &mut self,
        lossy_quality: u8,
        width: u16,
        height: u16,
        y_buf: Vec<u8>,
        u_buf: Vec<u8>,
        v_buf: Vec<u8>,
    ) {
        let mb_width = width.div_ceil(16);
        let mb_height = height.div_ceil(16);
        self.macroblock_width = mb_width;
        self.macroblock_height = mb_height;
        self.frame = Frame {
            width,
            height,

            ybuf: y_buf,
            ubuf: u_buf,
            vbuf: v_buf,

            version: 0,

            keyframe: true,
            for_display: true,
            pixel_type: 0,

            filter_type: false,
            filter_level: 0,
            sharpness_level: 0,
        };

        self.top_complexity = vec![Complexity::default(); usize::from(mb_width)];
        self.top_b_pred = vec![IntraMode::default(); 4 * usize::from(mb_width)];
        self.left_b_pred = [IntraMode::default(); 4];

        self.token_probs = COEFF_PROBS;

        // choosing the quantization quality based on the quality passed in
        if lossy_quality > 100 {
            panic!("lossy quality must be between 0 and 100");
        }

        let quant_index: u8 = (127 - u16::from(lossy_quality) * 127 / 100) as u8;
        self.frame.filter_level = (f64::from(AC_QUANT[usize::from(quant_index)]) * FILTER_PER_STEP).min(FILTER_MAX) as u8;
        let quant_index_usize: usize = quant_index as usize;

        let (y2, uv_delta) = (Y2_QUANT_DELTA, UV_QUANT_DELTA);
        let shifted = |delta: i8| (i32::from(quant_index) + i32::from(delta)).clamp(0, 127) as usize;
        let quantization_indices = QuantizationIndices {
            yac_abs: quant_index,
            y2dc_delta: (y2 != 0).then_some(y2),
            y2ac_delta: (y2 != 0).then_some(y2),
            uvdc_delta: (uv_delta != 0).then_some(uv_delta),
            uvac_delta: (uv_delta != 0).then_some(uv_delta),
            ..Default::default()
        };
        self.quantization_indices = quantization_indices;

        let segment = Segment {
            ydc: DC_QUANT[quant_index_usize],
            yac: AC_QUANT[quant_index_usize],
            y2dc: DC_QUANT[shifted(y2)] * 2,
            y2ac: ((i32::from(AC_QUANT[shifted(y2)]) * 155 / 100) as i16).max(8),
            uvdc: DC_QUANT[shifted(uv_delta)].min(132),
            uvac: AC_QUANT[shifted(uv_delta)],
            ..Default::default()
        };
        self.segments[0] = segment;

        self.left_border_y = [129u8; 16 + 1];
        self.left_border_u = [129u8; 8 + 1];
        self.left_border_v = [129u8; 8 + 1];

        self.top_border_y = vec![127u8; usize::from(self.macroblock_width) * 16 + 4];
        self.top_border_u = vec![127u8; usize::from(self.macroblock_width) * 8];
        self.top_border_v = vec![127u8; usize::from(self.macroblock_width) * 8];
    }

    // this is for all the luma modes except B
    fn get_predicted_luma_block_16x16(&self, luma_mode: LumaMode, mbx: usize, mby: usize) -> [u8; LUMA_BLOCK_SIZE] {
        let stride = LUMA_STRIDE;

        let mbw = self.macroblock_width;

        let mut y_with_border = create_border_luma(mbx, mby, mbw.into(), &self.top_border_y, &self.left_border_y);

        // do the prediction
        match luma_mode {
            LumaMode::V => predict_vpred(&mut y_with_border, 16, 1, 1, stride),
            LumaMode::H => predict_hpred(&mut y_with_border, 16, 1, 1, stride),
            LumaMode::TM => predict_tmpred(&mut y_with_border, 16, 1, 1, stride),
            LumaMode::DC => predict_dcpred(&mut y_with_border, 16, stride, mby != 0, mbx != 0),
            LumaMode::B => unreachable!(),
        }

        y_with_border
    }

    // gets the luma blocks with the DCT applied to them
    fn get_luma_blocks_from_predicted_16x16(
        &self,
        predicted_y_block: &[u8; LUMA_BLOCK_SIZE],
        mbx: usize,
        mby: usize,
    ) -> [i32; 16 * 16] {
        let stride = LUMA_STRIDE;
        let width = usize::from(self.macroblock_width * 16);
        let mut luma_blocks = [0i32; 16 * 16];

        for block_y in 0..4 {
            for block_x in 0..4 {
                // the index on the luma block
                let block_index = block_y * 16 * 4 + block_x * 16;
                let border_block_index = (block_y * 4 + 1) * stride + block_x * 4 + 1;
                let y_data_block_index = (mby * 16 + block_y * 4) * width + mbx * 16 + block_x * 4;

                let mut block = [0i32; 16];
                for y in 0..4 {
                    for x in 0..4 {
                        let predicted_index = border_block_index + y * stride + x;
                        let predicted_value = predicted_y_block[predicted_index];
                        let actual_index = y_data_block_index + y * width + x;
                        let actual_value = self.frame.ybuf[actual_index];
                        block[y * 4 + x] = i32::from(actual_value) - i32::from(predicted_value);
                    }
                }

                // transform block before copying it into main block
                transform::dct4x4(&mut block);

                luma_blocks[block_index..][..16].copy_from_slice(&block);
            }
        }

        luma_blocks
    }

    /// The levels of a 16x16 predicted macroblock and their bits.
    fn quantise_luma_16x16(&self, luma_blocks: &[i32; 16 * 16], segment: &Segment, mbx: usize) -> (LumaLevels, f64) {
        let mut coeffs0 = get_coeffs0_from_block(luma_blocks);
        transform::wht4x4(&mut coeffs0);
        let y2_context = self.y2_context(mbx);
        let y2 = self
            .rate_model
            .quantise(Plane::Y2, &coeffs0, Steps { dc: segment.y2dc, ac: segment.y2ac }, 0, y2_context);
        let mut bits = self.rate_model.block_bits(Plane::Y2, &y2, 0, y2_context);

        let mut y = [0; 16 * 16];
        let mut contexts = self.luma_contexts(mbx);
        let blocks = luma_blocks.as_chunks::<16>().0.iter().zip(y.as_chunks_mut::<16>().0);
        for (index, (block, levels)) in blocks.enumerate() {
            let context = contexts.of(index);
            *levels = self.rate_model.quantise(
                Plane::YCoeff1,
                block,
                Steps { dc: segment.ydc, ac: segment.yac },
                1,
                context,
            );
            bits += self.rate_model.block_bits(Plane::YCoeff1, levels, 1, context);
            contexts.set(index, levels);
        }

        (LumaLevels { y2, y }, bits)
    }

    fn get_dequantized_blocks_from_coeffs_luma_16x16(&self, levels: &LumaLevels) -> [i32; 16 * 16] {
        let segment = self.segments[0];

        let mut y2 = levels.y2;
        for (k, y2_coeff) in y2.iter_mut().enumerate() {
            let quant = if k > 0 { segment.y2ac } else { segment.y2dc };
            *y2_coeff *= i32::from(quant);
        }
        transform::iwht4x4(&mut y2);

        // de-quantize the y blocks as well as do the inverse transform
        let mut residue = levels.y;
        for (luma_block, dc) in residue.chunks_exact_mut(16).zip(y2) {
            for y_value in luma_block[1..].iter_mut() {
                *y_value *= i32::from(segment.yac);
            }
            luma_block[0] = dc;
            transform::idct4x4(luma_block);
        }
        residue
    }

    // Transforms the luma macroblock in the following ways
    // 1. Does the luma prediction and subtracts from the block
    // 2. Converts the block so each 4x4 subblock is contiguous within the block
    // 3. Does the DCT on each subblock
    // 4. Quantizes the block and dequantizes each subblock
    // 5. Calculates the quantized block - this can be used to calculate how accurate the
    // result is and is used to populate the borders for the next macroblock
    fn transform_luma_block(&mut self, mbx: usize, mby: usize, macroblock_info: &MacroblockInfo) -> LumaLevels {
        if macroblock_info.luma_mode == LumaMode::B {
            if let Some(bpred_modes) = macroblock_info.luma_bpred {
                return self.transform_luma_blocks_4x4(bpred_modes, mbx, mby);
            } else {
                panic!("Invalid, need bpred modes for luma mode B");
            }
        }

        let mut y_with_border = self.get_predicted_luma_block_16x16(macroblock_info.luma_mode, mbx, mby);
        let luma_blocks = self.get_luma_blocks_from_predicted_16x16(&y_with_border, mbx, mby);

        let segment = self.segments[macroblock_info.segment_id.unwrap_or(0)];

        // get coeffs
        let (levels, _) = self.quantise_luma_16x16(&luma_blocks, &segment, mbx);

        // now we're essentially applying the same functions as the decoder in order to ensure
        // that the border is the same as the one used for the decoder in the same macroblock
        let dequantized_blocks = self.get_dequantized_blocks_from_coeffs_luma_16x16(&levels);

        // re-use the y_with_border from earlier since the prediction is still valid
        // applies the same thing as the decoder so that the border will line up
        for y in 0usize..4 {
            for x in 0usize..4 {
                let i = x + y * 4;
                // Create a reference to a [i32; 16] array for add_residue (slices of size 16 do not work).
                let rb: &[i32; 16] = dequantized_blocks[i * 16..][..16].try_into().unwrap();
                let y0 = 1 + y * 4;
                let x0 = 1 + x * 4;

                add_residue(&mut y_with_border, rb, y0, x0, LUMA_STRIDE);
            }
        }

        // set borders from values
        for (y, border_value) in self.left_border_y.iter_mut().enumerate() {
            *border_value = y_with_border[y * LUMA_STRIDE + 16];
        }

        for (x, border_value) in self.top_border_y[mbx * 16..][..16].iter_mut().enumerate() {
            *border_value = y_with_border[16 * LUMA_STRIDE + x + 1];
        }

        levels
    }

    // this is for transforming the luma blocks for each subblock independently
    // meaning the luma mode is B
    fn transform_luma_blocks_4x4(&mut self, bpred_modes: [IntraMode; 16], mbx: usize, mby: usize) -> LumaLevels {
        let mut luma_levels = [0i32; 16 * 16];
        let mut contexts = self.luma_contexts(mbx);
        let stride = 1usize + 16 + 4;
        let mbw = self.macroblock_width;
        let width = usize::from(mbw * 16);

        let mut y_with_border = create_border_luma(mbx, mby, mbw.into(), &self.top_border_y, &self.left_border_y);

        let segment = self.segments[0];

        for sby in 0usize..4 {
            for sbx in 0usize..4 {
                let i = sby * 4 + sbx;
                let y0 = sby * 4 + 1;
                let x0 = sbx * 4 + 1;

                predict_subblock(&mut y_with_border, bpred_modes[i], x0, y0);

                let block_index = sby * 16 * 4 + sbx * 16;
                let mut current_subblock = [0i32; 16];

                // subtract actual values here
                let border_subblock_index = y0 * stride + x0;
                let y_data_block_index = (mby * 16 + sby * 4) * width + mbx * 16 + sbx * 4;
                for y in 0..4 {
                    for x in 0..4 {
                        let predicted_index = border_subblock_index + y * stride + x;
                        let predicted_value = y_with_border[predicted_index];
                        let actual_index = y_data_block_index + y * width + x;
                        let actual_value = self.frame.ybuf[actual_index];
                        current_subblock[y * 4 + x] = i32::from(actual_value) - i32::from(predicted_value);
                    }
                }

                transform::dct4x4(&mut current_subblock);

                // quantize and de-quantize the subblock
                let levels = self.rate_model.quantise(Plane::YCoeff0, &current_subblock, Steps { dc: segment.ydc, ac: segment.yac }, 0, contexts.of(i));
                contexts.set(i, &levels);
                luma_levels[block_index..][..16].copy_from_slice(&levels);
                for (index, (y_value, level)) in current_subblock.iter_mut().zip(levels).enumerate() {
                    *y_value = level * i32::from(if index > 0 { segment.yac } else { segment.ydc });
                }
                transform::idct4x4(&mut current_subblock);
                add_residue(&mut y_with_border, &current_subblock, y0, x0, stride);
            }
        }

        // set borders from values
        for (y, border_value) in self.left_border_y.iter_mut().enumerate() {
            *border_value = y_with_border[y * stride + 16];
        }

        for (x, border_value) in self.top_border_y[mbx * 16..][..16].iter_mut().enumerate() {
            *border_value = y_with_border[16 * stride + x + 1];
        }

        LumaLevels { y2: [0; 16], y: luma_levels }
    }

    fn get_predicted_chroma_block(
        &self,
        chroma_mode: ChromaMode,
        mbx: usize,
        mby: usize,
        top_border: &[u8],
        left_border: &[u8],
    ) -> [u8; CHROMA_BLOCK_SIZE] {
        let mut chroma_with_border = create_border_chroma(mbx, mby, top_border, left_border);

        match chroma_mode {
            ChromaMode::DC => {
                predict_dcpred(&mut chroma_with_border, 8, CHROMA_STRIDE, mby != 0, mbx != 0);
            }
            ChromaMode::V => {
                predict_vpred(&mut chroma_with_border, 8, 1, 1, CHROMA_STRIDE);
            }
            ChromaMode::H => {
                predict_hpred(&mut chroma_with_border, 8, 1, 1, CHROMA_STRIDE);
            }
            ChromaMode::TM => {
                predict_tmpred(&mut chroma_with_border, 8, 1, 1, CHROMA_STRIDE);
            }
        }

        chroma_with_border
    }

    fn get_chroma_blocks_from_predicted(
        &self,
        predicted_chroma: &[u8; CHROMA_BLOCK_SIZE],
        chroma_data: &[u8],
        mbx: usize,
        mby: usize,
    ) -> [i32; 16 * 4] {
        let mut chroma_blocks = [0i32; 16 * 4];
        let stride = CHROMA_STRIDE;

        let chroma_width = usize::from(self.macroblock_width * 8);

        for block_y in 0..2 {
            for block_x in 0..2 {
                // the index on the chroma block
                let block_index = block_y * 16 * 2 + block_x * 16;
                let border_block_index = (block_y * 4 + 1) * stride + block_x * 4 + 1;
                let chroma_data_block_index = (mby * 8 + block_y * 4) * chroma_width + mbx * 8 + block_x * 4;

                let mut chroma_block = [0i32; 16];
                for y in 0..4 {
                    for x in 0..4 {
                        let predicted_index = border_block_index + y * stride + x;
                        let predicted_value = predicted_chroma[predicted_index];
                        let actual_index = chroma_data_block_index + y * chroma_width + x;
                        let actual_value = chroma_data[actual_index];
                        chroma_block[y * 4 + x] = i32::from(actual_value) - i32::from(predicted_value);
                    }
                }

                transform::dct4x4(&mut chroma_block);

                chroma_blocks[block_index..][..16].copy_from_slice(&chroma_block);
            }
        }

        chroma_blocks
    }

    /// The levels of the four blocks of a chroma plane and their bits.
    fn quantise_chroma(&self, chroma_blocks: &[i32; 16 * 4], plane: ChromaPlane, mbx: usize) -> (ChromaCoeffs, f64) {
        let mut chroma_coeffs: ChromaCoeffs = [0i32; 16 * 4];
        let segment = self.segments[0];
        let mut contexts = self.chroma_contexts(plane, mbx);
        let mut bits = 0.0;

        let blocks = chroma_blocks.as_chunks::<16>().0.iter().zip(chroma_coeffs.as_chunks_mut::<16>().0);
        for (index, (block, levels)) in blocks.enumerate() {
            let context = contexts.of(index);
            *levels = self.rate_model.quantise(
                Plane::Chroma,
                block,
                Steps { dc: segment.uvdc, ac: segment.uvac },
                0,
                context,
            );
            bits += self.rate_model.block_bits(Plane::Chroma, levels, 0, context);
            contexts.set(index, levels);
        }

        (chroma_coeffs, bits)
    }

    fn get_dequantized_blocks_from_coeffs_chroma(&self, chroma_coeffs: &ChromaCoeffs) -> [i32; 16 * 4] {
        let mut dequantized_blocks = [0i32; 16 * 4];
        let segment = self.segments[0];

        for (coeffs_block, dequant_block) in chroma_coeffs
            .chunks_exact(16)
            .zip(dequantized_blocks.chunks_exact_mut(16))
        {
            for ((index, &coeff), dequant_value) in coeffs_block.iter().enumerate().zip(dequant_block.iter_mut()) {
                let quant = if index > 0 { segment.uvac } else { segment.uvdc };
                *dequant_value = coeff * i32::from(quant);
            }

            transform::idct4x4(dequant_block);
        }

        dequantized_blocks
    }

    fn transform_chroma_blocks(
        &mut self,
        mbx: usize,
        mby: usize,
        chroma_mode: ChromaMode,
    ) -> (ChromaCoeffs, ChromaCoeffs) {
        let stride = CHROMA_STRIDE;

        let mut predicted_u =
            self.get_predicted_chroma_block(chroma_mode, mbx, mby, &self.top_border_u, &self.left_border_u);
        let mut predicted_v =
            self.get_predicted_chroma_block(chroma_mode, mbx, mby, &self.top_border_v, &self.left_border_v);

        let u_blocks = self.get_chroma_blocks_from_predicted(&predicted_u, &self.frame.ubuf, mbx, mby);
        let v_blocks = self.get_chroma_blocks_from_predicted(&predicted_v, &self.frame.vbuf, mbx, mby);

        let (u_coeffs, _) = self.quantise_chroma(&u_blocks, ChromaPlane::U, mbx);
        let (v_coeffs, _) = self.quantise_chroma(&v_blocks, ChromaPlane::V, mbx);

        let quantized_u_residue = self.get_dequantized_blocks_from_coeffs_chroma(&u_coeffs);
        let quantized_v_residue = self.get_dequantized_blocks_from_coeffs_chroma(&v_coeffs);

        for y in 0usize..2 {
            for x in 0usize..2 {
                let i = x + y * 2;
                let urb: &[i32; 16] = quantized_u_residue[i * 16..][..16].try_into().unwrap();

                let y0 = 1 + y * 4;
                let x0 = 1 + x * 4;
                add_residue(&mut predicted_u, urb, y0, x0, stride);

                let vrb: &[i32; 16] = quantized_v_residue[i * 16..][..16].try_into().unwrap();

                add_residue(&mut predicted_v, vrb, y0, x0, stride);
            }
        }

        // set borders
        for ((y, u_border_value), v_border_value) in self
            .left_border_u
            .iter_mut()
            .enumerate()
            .zip(self.left_border_v.iter_mut())
        {
            *u_border_value = predicted_u[y * stride + 8];
            *v_border_value = predicted_v[y * stride + 8];
        }

        for ((x, u_border_value), v_border_value) in self.top_border_u[mbx * 8..][..8]
            .iter_mut()
            .enumerate()
            .zip(self.top_border_v[mbx * 8..][..8].iter_mut())
        {
            *u_border_value = predicted_u[8 * stride + x + 1];
            *v_border_value = predicted_v[8 * stride + x + 1];
        }

        (u_coeffs, v_coeffs)
    }
}

/// Predicts one 4x4 block of a luma macroblock with its border.
fn predict_subblock(ws: &mut [u8; LUMA_BLOCK_SIZE], mode: IntraMode, x0: usize, y0: usize) {
    let stride = LUMA_STRIDE;
    match mode {
        IntraMode::TM => predict_tmpred(ws, 4, x0, y0, stride),
        IntraMode::VE => predict_bvepred(ws, x0, y0, stride),
        IntraMode::HE => predict_bhepred(ws, x0, y0, stride),
        IntraMode::DC => predict_bdcpred(ws, x0, y0, stride),
        IntraMode::LD => predict_bldpred(ws, x0, y0, stride),
        IntraMode::RD => predict_brdpred(ws, x0, y0, stride),
        IntraMode::VR => predict_bvrpred(ws, x0, y0, stride),
        IntraMode::VL => predict_bvlpred(ws, x0, y0, stride),
        IntraMode::HD => predict_bhdpred(ws, x0, y0, stride),
        IntraMode::HU => predict_bhupred(ws, x0, y0, stride),
    }
}

fn get_coeffs0_from_block(blocks: &[i32; 16 * 16]) -> [i32; 16] {
    let mut coeffs0 = [0i32; 16];
    for (coeff, first_coeff_value) in coeffs0.iter_mut().zip(blocks.iter().step_by(16)) {
        *coeff = *first_coeff_value;
    }
    coeffs0
}

pub(crate) fn encode_frame_lossy<W: Write>(
    writer: W,
    data: &[u8],
    width: u32,
    height: u32,
    color: ColorType,
    lossy_quality: u8,
) -> Result<(), EncodingError> {
    encode_frame_lossy_partitions(writer, data, width, height, color, lossy_quality, 1)
}

/// `partitions` (1, 2, 4 or 8) residual partitions, macroblock rows alternate between them
pub(crate) fn encode_frame_lossy_partitions<W: Write>(
    writer: W,
    data: &[u8],
    width: u32,
    height: u32,
    color: ColorType,
    lossy_quality: u8,
    partitions: usize,
) -> Result<(), EncodingError> {
    let mut vp8_encoder = Vp8Encoder::new(writer, partitions);

    let width = width.try_into().map_err(|_| EncodingError::InvalidDimensions)?;
    let height = height.try_into().map_err(|_| EncodingError::InvalidDimensions)?;

    vp8_encoder.encode_image(data, color, width, height, lossy_quality)?;

    Ok(())
}
