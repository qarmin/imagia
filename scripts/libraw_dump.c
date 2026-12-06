/* Reference dump of a camera raw file through the public LibRaw API: `libraw_dump <file> <mosaic.pgm> [developed.ppm]`
 * (`libraw_dump --time file...` times open and unpack instead). For sRAW/mRAW files (no mosaic) the environment
 * variable `LIBRAW_RGB_OUT=file.ppm` receives the decoded 16-bit RGB image (raw_width x raw_height).
 * stdout: key=value lines (sizes, CFA, levels, white balance, matrices); the mosaic is the unprocessed sensor data
 * (raw_width x raw_height, 16-bit big-endian PGM, no black subtraction); the optional PPM is LibRaw's own
 * development (camera white balance, sRGB, 16-bit, linear: no gamma, no auto brightness; demosaicing by
 * `LIBRAW_QUALITY`, default 0 = bilinear, 3 = AHD).
 * Build: scripts/build_raw_tools.sh. Used by scripts/verify_raw_libraw.py; the output is a test oracle only. */
#include <libraw/libraw.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

static double now_ms(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000.0 + t.tv_nsec / 1e6;
}

/* `libraw_dump --time file...`: best of five open+unpack runs per file in milliseconds, nothing written. */
static int time_files(int argc, char **argv) {
    for (int f = 2; f < argc; f++) {
        double best = 1e30;
        for (int run = 0; run < 5; run++) {
            libraw_data_t *raw = libraw_init(0);
            double start = now_ms();
            int err = libraw_open_file(raw, argv[f]);
            if (!err) err = libraw_unpack(raw);
            double took = now_ms() - start;
            libraw_close(raw);
            if (err) { printf("%s\terror %s\n", argv[f], libraw_strerror(err)); best = -1; break; }
            if (took < best) best = took;
        }
        if (best >= 0) printf("%s\tunpack %.1f ms\n", argv[f], best);
    }
    return 0;
}

static int write_pgm(const char *path, const unsigned short *data, int w, int h) {
    FILE *f = fopen(path, "wb");
    if (!f) return 1;
    fprintf(f, "P5\n%d %d\n65535\n", w, h);
    for (long i = 0; i < (long)w * h; i++) {
        fputc(data[i] >> 8, f);
        fputc(data[i] & 255, f);
    }
    return fclose(f);
}

int main(int argc, char **argv) {
    if (argc > 1 && !strcmp(argv[1], "--time")) return time_files(argc, argv);
    if (argc < 3) {
        fprintf(stderr, "usage: %s file mosaic.pgm [developed.ppm]\n", argv[0]);
        return 2;
    }
    libraw_data_t *raw = libraw_init(0);
    int err = libraw_open_file(raw, argv[1]);
    if (err) { printf("error=open %s\n", libraw_strerror(err)); return 1; }
    err = libraw_unpack(raw);
    if (err) { printf("error=unpack %s\n", libraw_strerror(err)); return 1; }
    libraw_iparams_t *i = &raw->idata;
    libraw_image_sizes_t *s = &raw->sizes;
    libraw_colordata_t *c = &raw->color;
    printf("make=%s\nmodel=%s\nraw_width=%d\nraw_height=%d\nwidth=%d\nheight=%d\nleft_margin=%d\ntop_margin=%d\n",
           i->make, i->model, s->raw_width, s->raw_height, s->width, s->height, s->left_margin, s->top_margin);
    printf("colors=%d\ncdesc=%s\nfilters=%u\nflip=%d\n", i->colors, i->cdesc, i->filters, s->flip);
    printf("black=%u\nmaximum=%u\ndata_maximum=%u\n", c->black, c->maximum, c->data_maximum);
    printf("cblack=");
    for (int k = 0; k < 10; k++) printf("%u ", c->cblack[k]);
    printf("\ncam_mul=%g %g %g %g\npre_mul=%g %g %g %g\n", c->cam_mul[0], c->cam_mul[1], c->cam_mul[2], c->cam_mul[3],
           c->pre_mul[0], c->pre_mul[1], c->pre_mul[2], c->pre_mul[3]);
    printf("cfa6=");
    for (int r = 0; r < 6; r++) for (int k = 0; k < 6; k++) { int v = libraw_COLOR(raw, r, k); printf("%d ", v == 3 ? 1 : v); }
    printf("\ncam_xyz=");
    for (int r = 0; r < 4; r++) for (int k = 0; k < 3; k++) printf("%g ", c->cam_xyz[r][k]);
    printf("\n");
    if (raw->rawdata.raw_image) {
        if (write_pgm(argv[2], raw->rawdata.raw_image, s->raw_width, s->raw_height)) { printf("error=write mosaic\n"); return 1; }
        printf("mosaic=raw_image\n");
    } else if (raw->rawdata.color4_image || raw->rawdata.color3_image) {
        printf("mosaic=none (%s)\n", raw->rawdata.color3_image ? "color3_image" : "color4_image");
        const char *rgb_path = getenv("LIBRAW_RGB_OUT");
        if (rgb_path) {
            FILE *f = fopen(rgb_path, "wb");
            fprintf(f, "P6\n%d %d\n65535\n", s->raw_width, s->raw_height);
            for (long k = 0; k < (long)s->raw_width * s->raw_height; k++) {
                for (int ch = 0; ch < 3; ch++) {
                    unsigned short v = raw->rawdata.color3_image ? raw->rawdata.color3_image[k][ch] : raw->rawdata.color4_image[k][ch];
                    fputc(v >> 8, f); fputc(v & 255, f);
                }
            }
            fclose(f);
        }
    } else {
        printf("mosaic=none\n");
    }
    if (argc > 3) {
        raw->params.output_bps = 16;
        raw->params.gamm[0] = raw->params.gamm[1] = 1.0;
        raw->params.no_auto_bright = 1;
        raw->params.use_camera_wb = 1;
        raw->params.output_color = 1;
        const char *qual = getenv("LIBRAW_QUALITY");
        raw->params.user_qual = qual ? atoi(qual) : 0;
        err = libraw_dcraw_process(raw);
        if (err) { printf("error=process %s\n", libraw_strerror(err)); return 1; }
        libraw_processed_image_t *img = libraw_dcraw_make_mem_image(raw, &err);
        if (!img) { printf("error=make_mem_image\n"); return 1; }
        FILE *f = fopen(argv[3], "wb");
        fprintf(f, "P6\n%d %d\n65535\n", img->width, img->height);
        const unsigned short *p = (const unsigned short *)img->data;
        for (long k = 0; k < (long)img->width * img->height * 3; k++) { fputc(p[k] >> 8, f); fputc(p[k] & 255, f); }
        fclose(f);
        printf("developed=%dx%d\n", img->width, img->height);
        libraw_dcraw_clear_mem(img);
    }
    libraw_close(raw);
    return 0;
}
