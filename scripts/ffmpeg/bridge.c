// The part of FFmpeg that the video player uses, behind an interface that does not change with
// FFmpeg's structures: one reader decodes one stream of a file. Times are in 100 ns.
#define COBJMACROS
#include <libavcodec/avcodec.h>
#include <libavformat/avformat.h>
#include <libavutil/hwcontext.h>
#include <libavutil/hwcontext_d3d11va.h>
#include <libavutil/imgutils.h>
#include <libavutil/mastering_display_metadata.h>
#include <libavutil/opt.h>
#include <libavutil/pixdesc.h>
#include <libswresample/swresample.h>
#include <libswscale/swscale.h>

#define EXPORT __declspec(dllexport)
#define VERSION 5

static const AVRational TICKS = {1, 10000000};

// Empty lists instead of FFmpeg's transforms with whole numbers and doubles, which none of the decoders
// in build.sh use. The linker then leaves their code out.
const void *const ff_tx_codelet_list_int32_c[] = {NULL};
const void *const ff_tx_codelet_list_double_c[] = {NULL};

enum { NV12, P010, BGRX }; // The last with an opaque alpha, which the compositor would use.

typedef struct {
    int32_t width, height, aspect_across, aspect_down, rate, rate_base;
    int32_t format;                  // One of the above.
    int32_t full_range;              // 1 for full, 0 for limited range.
    int32_t matrix, primaries, transfer; // Numbers of ITU-T H.273.
    int32_t sample_rate, channels;   // Sound comes as interleaved 32 bit floats.
    int32_t peak;                    // Brightest value of an HDR file in cd/m2, 0 if unknown.
    int32_t subtitles;               // 1 if the file has some that are meant to be shown at once.
    int64_t duration;                // Of the whole file, 0 if unknown.
} Info;

typedef struct {
    AVFormatContext *file;
    AVCodecContext *codec;
    AVPacket *packet;
    AVFrame *frame;
    struct SwsContext *scale;
    SwrContext *resample;
    AVChannelLayout layout;
    // What the resampler was made for. A file can change it on the way.
    AVChannelLayout from_layout;
    int from_format, from_rate, rate;
    int stream, format, ending;
    int width, height; // Of every picture given out, even if the file changes its size on the way.
    int64_t next; // Where the next sample should start if it does not say.
    int room;     // Pictures on the graphics card besides those the level allows. 0: what FFmpeg asks for.
    int full;     // There was no room for one more.
} Reader;

EXPORT int bridge_version(void) { return VERSION; }

EXPORT void bridge_close(Reader *r) {
    if (!r) return;
    sws_freeContext(r->scale);
    swr_free(&r->resample);
    av_channel_layout_uninit(&r->layout);
    av_channel_layout_uninit(&r->from_layout);
    av_frame_free(&r->frame);
    av_packet_free(&r->packet);
    avcodec_free_context(&r->codec);
    avformat_close_input(&r->file);
    av_free(r);
}

static int output_format(enum AVPixelFormat format) {
    const AVPixFmtDescriptor *d = av_pix_fmt_desc_get(format);
    if (!d) return NV12;
    int halved = d->log2_chroma_w == 1 && d->log2_chroma_h == 1;
    if (d->flags & (AV_PIX_FMT_FLAG_RGB | AV_PIX_FMT_FLAG_PAL)) return BGRX;
    if (d->comp[0].depth > 8) return P010;
    return halved || d->nb_components < 3 ? NV12 : BGRX;
}

static enum AVPixelFormat pixel_format(int format) {
    return format == P010 ? AV_PIX_FMT_P010 : format == BGRX ? AV_PIX_FMT_BGRA : AV_PIX_FMT_NV12;
}

// How many pictures the level of a stream lets the decoder keep, or 0 if the codec has no such rule.
static int kept_pictures(const AVCodecContext *codec) {
    int64_t size = (int64_t)codec->coded_width * codec->coded_height;
    if (size <= 0) return 0;
    if (codec->codec_id == AV_CODEC_ID_H264) {
        // Table A-1 of H.264: the level, and how many blocks of 16x16 all pictures have together.
        static const int limits[][2] = {{10, 396},    {11, 900},    {12, 2376},   {20, 2376},   {21, 4752},
                                        {30, 8100},   {31, 18000},  {32, 20480},  {41, 32768},  {42, 34816},
                                        {50, 110400}, {52, 184320}, {62, 696320}};
        for (unsigned i = 0; i < FF_ARRAY_ELEMS(limits); i++)
            if (codec->level > 0 && codec->level <= limits[i][0])
                return av_clip((int)(limits[i][1] * INT64_C(256) / size), 1, 16);
    }
    if (codec->codec_id == AV_CODEC_ID_HEVC) {
        // Table A.8 of H.265: the level times 30, and how many points one picture can have.
        static const int limits[][2] = {{30, 36864},    {60, 122880},   {63, 245760},   {90, 552960},
                                        {93, 983040},   {123, 2228224}, {156, 8912896}, {186, 35651584}};
        for (unsigned i = 0; i < FF_ARRAY_ELEMS(limits); i++) {
            int64_t most = limits[i][1];
            if (codec->level > 0 && codec->level <= limits[i][0])
                return size * 4 <= most ? 16 : size * 2 <= most ? 12 : size * 4 <= most * 3 ? 8 : 6;
        }
    }
    return 0;
}

// FFmpeg always asks for the 16 pictures a stream could need at most. Few are so small.
static void take_fewer_pictures(AVCodecContext *codec, int room) {
    int kept = FFMAX3(kept_pictures(codec), codec->refs, codec->has_b_frames);
    AVBufferRef *reference = NULL;
    if (!kept_pictures(codec) ||
        avcodec_get_hw_frames_parameters(codec, codec->hw_device_ctx, AV_PIX_FMT_D3D11, &reference) < 0)
        return;
    AVHWFramesContext *frames = (AVHWFramesContext *)reference->data;
    if (frames->initial_pool_size > kept + room) {
        frames->initial_pool_size = kept + room;
        if (av_hwframe_ctx_init(reference) >= 0) {
            codec->hw_frames_ctx = reference;
            return;
        }
    }
    av_buffer_unref(&reference);
}

// Decode on the graphics card if it knows the format, else on the processor.
static enum AVPixelFormat choose_format(AVCodecContext *codec, const enum AVPixelFormat *formats) {
    const Reader *r = codec->opaque;
    enum AVPixelFormat other = AV_PIX_FMT_NONE;
    for (; *formats != AV_PIX_FMT_NONE; formats++) {
        if (*formats == AV_PIX_FMT_D3D11) {
            if (r->room) take_fewer_pictures(codec, r->room);
            return *formats;
        }
        const AVPixFmtDescriptor *d = av_pix_fmt_desc_get(*formats);
        if (other == AV_PIX_FMT_NONE && d && !(d->flags & AV_PIX_FMT_FLAG_HWACCEL)) other = *formats;
    }
    return other;
}

static int get_picture(AVCodecContext *codec, AVFrame *frame, int flags) {
    Reader *r = codec->opaque;
    int error = avcodec_default_get_buffer2(codec, frame, flags);
    if (error == AVERROR(ENOMEM) && codec->hw_frames_ctx && r->room) r->full = 1;
    return error;
}

// Without this the codec decodes on the processor, so errors do not matter.
static void use_device(AVCodecContext *codec, ID3D11Device *device) {
    AVBufferRef *reference = av_hwdevice_ctx_alloc(AV_HWDEVICE_TYPE_D3D11VA);
    if (!reference) return;
    AVD3D11VADeviceContext *context = ((AVHWDeviceContext *)reference->data)->hwctx;
    ID3D11Device_AddRef(device);
    context->device = device;
    if (av_hwdevice_ctx_init(reference) < 0) {
        av_buffer_unref(&reference);
        return;
    }
    codec->hw_device_ctx = reference;
    codec->get_format = choose_format;
    codec->get_buffer2 = get_picture;
}

static int open_reader(Reader *r, const char *path, int sound, int threads, ID3D11Device *device, Info *info) {
    int error = avformat_open_input(&r->file, path, NULL, NULL);
    if (error < 0) return error;
    if ((error = avformat_find_stream_info(r->file, NULL)) < 0) return error;
    const AVCodec *codec = NULL;
    enum AVMediaType type = sound ? AVMEDIA_TYPE_AUDIO : AVMEDIA_TYPE_VIDEO;
    r->stream = av_find_best_stream(r->file, type, -1, -1, &codec, 0);
    if (r->stream < 0) return r->stream;
    for (unsigned i = 0; i < r->file->nb_streams; i++) {
        AVStream *other = r->file->streams[i];
        other->discard = (int)i == r->stream ? AVDISCARD_DEFAULT : AVDISCARD_ALL;
        if (other->codecpar->codec_type == AVMEDIA_TYPE_SUBTITLE
            && other->disposition & (AV_DISPOSITION_DEFAULT | AV_DISPOSITION_FORCED))
            info->subtitles = 1;
    }
    AVStream *stream = r->file->streams[r->stream];
    if (!(r->codec = avcodec_alloc_context3(codec))) return AVERROR(ENOMEM);
    if ((error = avcodec_parameters_to_context(r->codec, stream->codecpar)) < 0) return error;
    r->codec->pkt_timebase = stream->time_base;
    r->codec->thread_count = threads;
    r->codec->opaque = r;
    if (device && !sound) use_device(r->codec, device);
    if ((error = avcodec_open2(r->codec, codec, NULL)) < 0) return error;
    r->packet = av_packet_alloc();
    r->frame = av_frame_alloc();
    if (!r->packet || !r->frame) return AVERROR(ENOMEM);
    if (r->file->duration > 0)
        info->duration = av_rescale_q(r->file->duration, AV_TIME_BASE_Q, TICKS);
    if (sound) {
        if (r->codec->ch_layout.nb_channels > 2)
            av_channel_layout_default(&r->layout, 2);
        else
            av_channel_layout_default(&r->layout, r->codec->ch_layout.nb_channels);
        info->sample_rate = r->rate = r->codec->sample_rate;
        info->channels = r->layout.nb_channels;
        return 0;
    }
    AVRational aspect = av_guess_sample_aspect_ratio(r->file, stream, NULL);
    AVRational rate = av_guess_frame_rate(r->file, stream, NULL);
    // Halved chroma needs even sizes.
    r->format = output_format(r->codec->pix_fmt);
    int even = r->format == BGRX ? ~0 : ~1;
    info->width = r->width = r->codec->width & even;
    info->height = r->height = r->codec->height & even;
    info->aspect_across = aspect.num > 0 ? aspect.num : 1;
    info->aspect_down = aspect.num > 0 ? aspect.den : 1;
    info->rate = rate.num;
    info->rate_base = rate.den;
    info->format = r->format;
    info->full_range = r->codec->color_range == AVCOL_RANGE_JPEG;
    info->matrix = r->codec->colorspace;
    info->primaries = r->codec->color_primaries;
    info->transfer = r->codec->color_trc;
    const AVPacketSideData *data = stream->codecpar->coded_side_data;
    int count = stream->codecpar->nb_coded_side_data;
    const AVPacketSideData *light = av_packet_side_data_get(data, count, AV_PKT_DATA_CONTENT_LIGHT_LEVEL);
    const AVPacketSideData *screen = av_packet_side_data_get(data, count, AV_PKT_DATA_MASTERING_DISPLAY_METADATA);
    if (light) info->peak = (int32_t)((const AVContentLightMetadata *)light->data)->MaxCLL;
    if (!info->peak && screen) {
        const AVMasteringDisplayMetadata *m = (const AVMasteringDisplayMetadata *)screen->data;
        if (m->has_luminance) info->peak = (int32_t)av_q2d(m->max_luminance);
    }
    return 0;
}

// `path` is UTF-8. `device` can be NULL. `room` is how many pictures the graphics card can have besides those that
// the level of the stream allows, or 0 for all it could need, once `bridge_next` has given up with -ENOMEM.
// Returns NULL and the error if the stream cannot be decoded.
EXPORT Reader *bridge_open(const char *path, int sound, int threads, ID3D11Device *device, int room, Info *info,
                           int *error) {
    memset(info, 0, sizeof *info);
    av_log_set_level(AV_LOG_QUIET);
    Reader *r = av_mallocz(sizeof *r);
    if (r) r->room = room;
    *error = r ? open_reader(r, path, sound, threads, device, info) : AVERROR(ENOMEM);
    if (*error < 0) {
        bridge_close(r);
        return NULL;
    }
    return r;
}

// The sound always leaves with the layout and rate the file began with.
static int prepare_resampler(Reader *r) {
    AVFrame *f = r->frame;
    if (r->resample && f->format == r->from_format && f->sample_rate == r->from_rate &&
        !av_channel_layout_compare(&f->ch_layout, &r->from_layout))
        return 0;
    swr_free(&r->resample);
    int error = av_channel_layout_copy(&r->from_layout, &f->ch_layout);
    if (error < 0) return error;
    r->from_format = f->format;
    r->from_rate = f->sample_rate;
    error = swr_alloc_set_opts2(&r->resample, &r->layout, AV_SAMPLE_FMT_FLT, r->rate, &f->ch_layout, f->format,
                                f->sample_rate, 0, NULL);
    return error < 0 ? error : swr_init(r->resample);
}

// Decode the next picture or piece of sound. Returns its size in bytes, 0 at the end.
EXPORT int bridge_next(Reader *r, int64_t *time, int64_t *duration) {
    for (;;) {
        int error = avcodec_receive_frame(r->codec, r->frame);
        // The stream keeps more pictures than its level allows. FFmpeg would only leave some out.
        if (r->full) return AVERROR(ENOMEM);
        if (error >= 0) break;
        if (error == AVERROR_EOF) return 0;
        if (error != AVERROR(EAGAIN)) return error;
        if (r->ending) return 0;
        while ((error = av_read_frame(r->file, r->packet)) >= 0 && r->packet->stream_index != r->stream)
            av_packet_unref(r->packet);
        r->ending = error < 0;
        // A damaged packet is left out, as other players do.
        avcodec_send_packet(r->codec, r->ending ? NULL : r->packet);
        av_packet_unref(r->packet);
    }
    AVFrame *f = r->frame;
    AVRational base = r->file->streams[r->stream]->time_base;
    int sound = r->codec->codec_type == AVMEDIA_TYPE_AUDIO;
    *time = f->best_effort_timestamp == AV_NOPTS_VALUE ? r->next : av_rescale_q(f->best_effort_timestamp, base, TICKS);
    if (sound) {
        *duration = av_rescale(f->nb_samples, 10000000, f->sample_rate);
    } else {
        AVRational rate = av_guess_frame_rate(r->file, r->file->streams[r->stream], f);
        *duration = f->duration > 0 ? av_rescale_q(f->duration, base, TICKS)
                    : rate.num > 0  ? av_rescale_q(1, av_inv_q(rate), TICKS)
                                    : 0;
    }
    r->next = *time + *duration;
    if (sound) {
        int error = prepare_resampler(r);
        if (error < 0) return error;
        return swr_get_out_samples(r->resample, f->nb_samples) * r->layout.nb_channels * (int)sizeof(float);
    }
    // A picture on the graphics card is copied as it is, so it must be large enough.
    if (f->format == AV_PIX_FMT_D3D11 && (f->width < r->width || f->height < r->height)) return AVERROR_PATCHWELCOME;
    return av_image_get_buffer_size(pixel_format(r->format), r->width, r->height, 1);
}

// The texture array that holds what `bridge_next` decoded and the place in it, or NULL if that is in
// memory. It is valid until the next call.
EXPORT ID3D11Texture2D *bridge_texture(Reader *r, int *index) {
    if (r->frame->format != AV_PIX_FMT_D3D11) return NULL;
    *index = (int)(intptr_t)r->frame->data[1];
    return (ID3D11Texture2D *)r->frame->data[0];
}

// Copy what `bridge_next` decoded into memory, without gaps between rows. Returns the bytes written.
EXPORT int bridge_copy(Reader *r, uint8_t *target, int size) {
    AVFrame *f = r->frame;
    if (r->codec->codec_type == AVMEDIA_TYPE_AUDIO) {
        int samples = swr_convert(r->resample, &target, size / (r->layout.nb_channels * (int)sizeof(float)),
                                  (const uint8_t **)f->extended_data, f->nb_samples);
        return samples < 0 ? samples : samples * r->layout.nb_channels * (int)sizeof(float);
    }
    int width = r->width, height = r->height;
    enum AVPixelFormat format = pixel_format(r->format);
    uint8_t *planes[4];
    int strides[4];
    int error = av_image_fill_arrays(planes, strides, target, format, width, height, 1);
    if (error < 0) return error;
    if (error > size) return AVERROR(EINVAL);
    r->scale = sws_getCachedContext(r->scale, f->width, f->height, f->format, width, height, format,
                                    SWS_BICUBIC | SWS_ACCURATE_RND | SWS_FULL_CHR_H_INT | SWS_FULL_CHR_H_INP,
                                    NULL, NULL, NULL);
    if (!r->scale) return AVERROR(EINVAL);
    // Keep the range of the levels; only a change to RGB needs to know the matrix.
    int full = f->color_range == AVCOL_RANGE_JPEG;
    const int *matrix = sws_getCoefficients(f->colorspace == AVCOL_SPC_UNSPECIFIED ? SWS_CS_DEFAULT : (int)f->colorspace);
    sws_setColorspaceDetails(r->scale, matrix, full, matrix, format == AV_PIX_FMT_BGRA ? 1 : full, 0, 1 << 16, 1 << 16);
    error = sws_scale(r->scale, (const uint8_t *const *)f->data, f->linesize, 0, f->height, planes, strides);
    return error < 0 ? error : size;
}

// Go to the last key frame at or before `time`.
EXPORT int bridge_seek(Reader *r, int64_t time) {
    AVStream *stream = r->file->streams[r->stream];
    int64_t at = av_rescale_q(time, TICKS, stream->time_base);
    if (time <= 0 && stream->start_time != AV_NOPTS_VALUE) at = stream->start_time;
    int error = av_seek_frame(r->file, r->stream, at, AVSEEK_FLAG_BACKWARD);
    // Some formats cannot seek by time but can start over.
    if (error < 0 && time <= 0) error = av_seek_frame(r->file, r->stream, 0, AVSEEK_FLAG_BYTE);
    avcodec_flush_buffers(r->codec);
    r->ending = 0;
    r->next = time;
    return error < 0 ? error : 0;
}
