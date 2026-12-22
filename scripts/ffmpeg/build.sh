#!/usr/bin/env bash
# Builds the FFmpeg libraries the video player links, as small as its formats allow (LGPL).
# Runs on Ubuntu with gcc-mingw-w64-x86-64, nasm, meson and ninja. Output: ./out
set -euo pipefail
FFMPEG=n8.0
DAV1D=1.5.1
root=$PWD
out=$root/out
export PKG_CONFIG_LIBDIR=$out/lib/pkgconfig PKG_CONFIG_PATH=
mkdir -p "$out" work && cd work

git clone -q --depth 1 -b "$DAV1D" https://code.videolan.org/videolan/dav1d.git
meson setup dav1d/build dav1d --cross-file dav1d/package/crossfiles/x86_64-w64-mingw32.meson \
  --prefix "$out" --libdir lib --buildtype release --default-library static \
  -Denable_tools=false -Denable_tests=false -Db_lto=false
ninja -C dav1d/build install

git clone -q --depth 1 -b v1.3.1 https://github.com/madler/zlib.git
make -s -C zlib -f win32/Makefile.gcc PREFIX=x86_64-w64-mingw32- libz.a
cp zlib/libz.a "$out/lib/" && cp zlib/zlib.h zlib/zconf.h "$out/include/"

git clone -q --depth 1 -b "$FFMPEG" https://git.ffmpeg.org/ffmpeg.git
cd ffmpeg
video=h264,hevc,libdav1d,av1,vp8,vp9,mpeg4,msmpeg4v1,msmpeg4v2,msmpeg4v3,h263,mpeg1video,mpeg2video,wmv1,wmv2,wmv3,vc1,theora,mjpeg,prores,dnxhd,flv,cinepak,rawvideo
picture=gif,png,apng,webp,bmp,tiff
audio=aac,aac_latm,mp3float,mp2float,opus,vorbis,flac,alac,ac3,eac3,dca,wmav1,wmav2,wmapro,wmalossless,pcm_s16le,pcm_s16be,pcm_s24le,pcm_s24be,pcm_s32le,pcm_f32le,pcm_u8,adpcm_ms,adpcm_ima_wav,amrnb,amrwb
demuxers=mov,matroska,avi,asf,flv,mpegts,mpegps,mpegvideo,m4v,h264,hevc,ivf,obu,ogg,gif,apng,image2,webp_pipe,png_pipe,jpeg_pipe,bmp_pipe,tiff_pipe,hls,dash,wav,mp3,flac,aac
parsers=h264,hevc,av1,vp8,vp9,mpeg4video,mpegvideo,vc1,h263,mjpeg,png,gif,webp,aac,aac_latm,ac3,dca,flac,mpegaudio,opus,vorbis
./configure --prefix="$out" --arch=x86_64 --target-os=mingw32 --cross-prefix=x86_64-w64-mingw32- \
  --pkg-config=pkg-config --pkg-config-flags=--static \
  --extra-cflags="-I$out/include -ffunction-sections -fdata-sections" --extra-ldflags="-L$out/lib -static" \
  --disable-everything --disable-programs --disable-doc --disable-avdevice --disable-avfilter \
  --disable-autodetect --disable-debug --enable-small \
  --enable-static --disable-shared \
  --enable-zlib --enable-libdav1d --enable-schannel --enable-network \
  --enable-d3d11va \
  --enable-hwaccel=h264_d3d11va,h264_d3d11va2,hevc_d3d11va,hevc_d3d11va2,vp9_d3d11va,vp9_d3d11va2,av1_d3d11va,av1_d3d11va2,mpeg2_d3d11va,mpeg2_d3d11va2,vc1_d3d11va,vc1_d3d11va2,wmv3_d3d11va,wmv3_d3d11va2 \
  --enable-protocol=file,http,https,tls,tcp,hls,crypto,data \
  --enable-decoder=$video,$picture,$audio --enable-demuxer=$demuxers --enable-parser=$parsers \
  --enable-bsf=h264_mp4toannexb,hevc_mp4toannexb,vp9_superframe_split,av1_frame_split,extract_extradata,aac_adtstoasc \
  --enable-encoder=png,mjpeg
make -s -j"$(nproc)"
make -s install
cp ffbuild/config.log config.h "$out/"
cd "$root"

# How much of it ends up in a program that uses all of it.
cat > work/size.c <<'C'
#include <libavcodec/avcodec.h>
#include <libavformat/avformat.h>
#include <libswresample/swresample.h>
#include <libswscale/swscale.h>
__declspec(dllexport) int probe(void *p) {
    AVFormatContext *f = 0;
    avformat_open_input(&f, p, 0, 0); avformat_find_stream_info(f, 0); av_read_frame(f, p);
    AVCodecContext *c = avcodec_alloc_context3(avcodec_find_decoder(f->streams[0]->codecpar->codec_id));
    avcodec_open2(c, 0, 0); avcodec_send_packet(c, p); avcodec_receive_frame(c, p);
    swr_alloc_set_opts2(p, p, 0, 0, p, 0, 0, 0, 0); swr_convert(p, p, 0, p, 0);
    return sws_scale_frame(sws_alloc_context(), p, p);
}
C
x86_64-w64-mingw32-gcc -O2 -shared -static -s -Wl,--gc-sections -I"$out/include" work/size.c -o "$out/size.dll" -L"$out/lib" \
  $(pkg-config --static --libs libavformat libavcodec libswscale libswresample libavutil)
ls -l "$out/size.dll" "$out/lib"/*.a
xz -9e -k "$out/size.dll" && ls -l "$out/size.dll.xz"
x86_64-w64-mingw32-objdump -p "$out/size.dll" | grep 'DLL Name' || true
