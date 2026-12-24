#!/usr/bin/env bash
# Cross-build the Windows x64 decoder DLL on Linux or WSL.
# Pass a build directory or use target/ffmpeg in this checkout. The DLL is in out/.
set -euo pipefail

for tool in git make meson ninja nasm pkg-config xz x86_64-w64-mingw32-gcc x86_64-w64-mingw32-objdump; do
  if ! command -v "$tool" >/dev/null; then
    printf 'Missing build tool: %s\n' "$tool" >&2
    exit 1
  fi
done

FFMPEG=n8.0
DAV1D=1.5.1
ZLIB=v1.3.1
jobs=${JOBS:-4}
# Tables for exceptions and stack traces, which C code does not need: 0.3 MB.
no_unwind='-fno-asynchronous-unwind-tables -fno-unwind-tables'
script_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
build_dir=$(realpath -m "${1:-$script_dir/../../target/ffmpeg}")
out=$build_dir/out
export PKG_CONFIG_LIBDIR=$out/lib/pkgconfig PKG_CONFIG_PATH=
mkdir -p "$out/licenses" "$build_dir/work"
cd "$build_dir/work"

checkout() {
  local url=$1 tag=$2 directory=$3
  if [[ ! -d "$directory/.git" ]]; then
    git clone --quiet --depth 1 --branch "$tag" "$url" "$directory"
  fi
  if [[ $(git -C "$directory" rev-parse HEAD) != $(git -C "$directory" rev-parse "refs/tags/$tag^{commit}") ]] ||
    ! git -C "$directory" diff --quiet HEAD; then
    printf '%s must be a clean checkout of %s\n' "$directory" "$tag" >&2
    exit 1
  fi
}

checkout https://code.videolan.org/videolan/dav1d.git "$DAV1D" dav1d
reconfigure=()
if [[ -f dav1d/build/meson-private/coredata.dat ]]; then
  reconfigure+=(--reconfigure)
fi
# The work is done in assembly. Level 3 makes the library 0.3 MB larger and decodes no faster.
meson setup "${reconfigure[@]}" dav1d/build dav1d \
  --cross-file "$PWD/dav1d/package/crossfiles/x86_64-w64-mingw32.meson" \
  --prefix "$out" --libdir lib --buildtype release --default-library static \
  -Denable_tools=false -Denable_tests=false -Db_lto=false \
  -Doptimization=2 "-Dc_args=$no_unwind"
ninja -C dav1d/build -j "$jobs" install

checkout https://github.com/madler/zlib.git "$ZLIB" zlib
make -s -C zlib -j "$jobs" -f win32/Makefile.gcc PREFIX=x86_64-w64-mingw32- LOC="$no_unwind" libz.a
cp zlib/libz.a "$out/lib/"
cp zlib/zlib.h zlib/zconf.h "$out/include/"

checkout https://github.com/FFmpeg/FFmpeg.git "$FFMPEG" ffmpeg
cd ffmpeg
video=h264,hevc,libdav1d,av1,vp8,vp9,mpeg4,msmpeg4v1,msmpeg4v2,msmpeg4v3,h263,mpeg1video,mpeg2video,wmv1,wmv2,wmv3,vc1,theora,mjpeg,prores,dnxhd,flv,cinepak,rawvideo
picture=gif,png,apng,webp,bmp,tiff
# bridge.c leaves out the transforms of aac_fixed and ac3_fixed.
audio=aac,aac_latm,mp3float,mp2float,opus,vorbis,flac,alac,ac3,eac3,dca,wmav1,wmav2,wmapro,wmalossless,pcm_s16le,pcm_s16be,pcm_s24le,pcm_s24be,pcm_s32le,pcm_f32le,pcm_u8,adpcm_ms,adpcm_ima_wav,amrnb,amrwb
demuxers=mov,matroska,avi,asf,flv,mpegts,mpegps,mpegvideo,m4v,h264,hevc,ivf,obu,ogg,gif,apng,image2,hls,wav,mp3,flac,aac
parsers=h264,hevc,av1,vp8,vp9,mpeg4video,mpegvideo,vc1,h263,mjpeg,png,gif,webp,aac,aac_latm,ac3,dca,flac,mpegaudio,opus,vorbis
./configure --prefix="$out" --arch=x86_64 --target-os=mingw32 --cross-prefix=x86_64-w64-mingw32- \
  --pkg-config=pkg-config --pkg-config-flags=--static \
  --extra-cflags="-I$out/include -ffunction-sections $no_unwind" --extra-ldflags="-L$out/lib -static" \
  --disable-everything --disable-programs --disable-doc --disable-avdevice --disable-avfilter \
  --disable-autodetect --disable-debug --enable-small \
  --enable-static --disable-shared --disable-gpl --disable-version3 --disable-nonfree \
  --enable-zlib --enable-libdav1d --enable-schannel --enable-network \
  --disable-fma4 --disable-xop \
  --enable-d3d11va \
  --enable-hwaccel=h264_d3d11va,h264_d3d11va2,hevc_d3d11va,hevc_d3d11va2,vp9_d3d11va,vp9_d3d11va2,av1_d3d11va,av1_d3d11va2,mpeg2_d3d11va,mpeg2_d3d11va2,vc1_d3d11va,vc1_d3d11va2,wmv3_d3d11va,wmv3_d3d11va2 \
  --enable-protocol=file,http,https,tls,tcp,hls,crypto,data \
  --enable-decoder=$video,$picture,$audio --enable-demuxer=$demuxers --enable-parser=$parsers \
  --enable-bsf=h264_mp4toannexb,hevc_mp4toannexb,vp9_superframe_split,av1_frame_split,extract_extradata,aac_adtstoasc
make -s -j "$jobs"
make -s install
cp ffbuild/config.log config.h config_components.h "$out/"
cp COPYING.LGPLv2.1 "$out/licenses/ffmpeg-COPYING.LGPLv2.1"
cp ../dav1d/COPYING "$out/licenses/dav1d-COPYING"
cp ../zlib/LICENSE "$out/licenses/zlib-LICENSE"

dll=$out/lively-ffmpeg.dll
# The linker leaves out unused functions. Do not add -fdata-sections: with it GCC for Windows puts
# tables that are filled at run time into .data, which writes 18 MB of zeros into the file.
link_flags=$(pkg-config --static --libs-only-l --libs-only-other libavformat libavcodec libswscale libswresample libavutil)
read -r -a libraries <<< "$link_flags"
x86_64-w64-mingw32-gcc -fuse-ld=bfd -O2 -shared -static -s -ffunction-sections $no_unwind \
  -Wl,--gc-sections,--no-insert-timestamp,-Map="$out/lively-ffmpeg.map" -I"$out/include" "$script_dir/bridge.c" \
  -o "$dll" -L"$out/lib" "${libraries[@]}"
xz --force --keep --threads=1 -9e "$dll"
wc -c "$dll" "$dll.xz"
x86_64-w64-mingw32-objdump -h "$dll"
